//! Dispatch playbook retrieval and decision audit log.
//!
//! With PostgreSQL + pgvector configured (libpq-style `PG*` variables), playbook rules are
//! embedded once with nomic-embed-text **on the CPU** (`options.num_gpu = 0`) and searched by
//! cosine distance. Every LLM decision and periodic KPI snapshots are stored for later analysis.
//!
//! Without a database, or while Ollama is unreachable, retrieval falls back to keyword
//! overlap in memory, so the simulator always runs.
//!
//! The playbook is synthetic: plausible dispatcher heuristics written for this demo, not
//! rules from Ulaanbaatar's transit operator.

use std::collections::HashSet;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use tokio_postgres::{Client, NoTls};

use crate::config::Settings;
use crate::controllers::{DecisionEntry, DispatchRequest};

#[derive(Clone, Debug, Serialize)]
pub struct Rule {
    pub id: String,
    pub title: String,
    pub body: String,
    pub via: &'static str,
}

pub const PLAYBOOK: [(&str, &str, &str); 10] = [
    (
        "jam-eastbound-west",
        "Eastbound jam west of the centre",
        "When eastbound traffic stalls between Sapporo and 10th Khoroolol, buses behind the jam bunch. Hold buses at \
      Tavan Shar and Sapporo rather than sending them into the queue.",
    ),
    (
        "westbound-gap-after-jam",
        "Westbound gap after an eastbound jam",
        "An eastbound jam empties the westbound leg roughly half a cycle later. Dispatch a standby bus from Officers' \
      Palace before westbound waits pass 20 minutes.",
    ),
    (
        "extreme-cold",
        "Extreme cold waiting limit",
        "At -25 C or colder, treat any wait over 20 minutes as a safety issue. Prioritise the platform with the longest \
      wait over overall headway evenness.",
    ),
    (
        "break-bunch-express",
        "Break a bunch with express service",
        "When two or three buses run within a minute of each other and the gap ahead of the lead bus is large, run the \
      lead bus express for one or two stops; the bus right behind serves those stops.",
    ),
    (
        "short-turn",
        "Short-turn to fill the opposite direction",
        "If one direction has a gap above twice the target headway and the other has a bunch, short-turn the last bus \
      of the bunch at an intermediate stop. Riders transfer, so only when it is under half full.",
    ),
    (
        "no-hold-full",
        "Do not hold full buses",
        "Holding a bus over 85% full delays many riders for little gain. Hold the emptier bus of a pair.",
    ),
    (
        "short-holds",
        "Prefer short holds in severe cold",
        "Holds over three minutes crowd platforms in severe cold. Prefer several short holds spread over buses.",
    ),
    (
        "standby-reserve",
        "Standby reserve",
        "Keep one standby bus in reserve until a jam has cleared. Use the first for the largest gap.",
    ),
    (
        "after-jam-release",
        "Spacing a released bunch",
        "When a jam clears, the buses it held arrive in the centre together. Space them by holding the second and \
      third buses at West Crossroads.",
    ),
    (
        "terminal-headway",
        "Depart terminals on headway",
        "At terminals, depart on headway rather than on schedule when the bus ahead left less than half a headway ago.",
    ),
];

fn tokens(text: &str) -> HashSet<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Turn the trigger situation into a short natural-language retrieval query.
pub fn build_query(telemetry: &Value) -> String {
    let k = &telemetry["kpis"];
    let jam = &telemetry["jam"];
    let mut parts: Vec<String> = telemetry["triggers"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if jam["active"].as_bool() == Some(true) {
        parts.push(format!(
            "{} jam {}",
            jam["direction"].as_str().unwrap_or(""),
            jam["segment"].as_str().unwrap_or("")
        ));
    }
    parts.push(format!(
        "eastbound longest wait {} min, westbound {} min",
        k["max_wait_east_min"], k["max_wait_west_min"]
    ));
    parts.push(format!("{} bunched buses, {} standby buses", k["bunched_buses"], k["standby_available"]));
    parts.push(format!("temperature {} C", telemetry["outside_temp_c"]));
    parts.join("; ")
}

pub fn keyword_search(query: &str, k: usize) -> Vec<Rule> {
    let q = tokens(query);
    let mut scored: Vec<(usize, usize)> = PLAYBOOK
        .iter()
        .enumerate()
        .map(|(i, (_, title, body))| (i, q.intersection(&tokens(&format!("{title} {body}"))).count()))
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    scored
        .into_iter()
        .take(k)
        .map(|(i, _)| {
            let (id, title, body) = PLAYBOOK[i];
            Rule { id: id.into(), title: title.into(), body: body.into(), via: "keyword" }
        })
        .collect()
}

fn vector_literal(values: &[f64]) -> String {
    let inner: Vec<String> = values.iter().map(|v| format!("{v:.6}")).collect();
    format!("[{}]", inner.join(","))
}

#[derive(Clone, Serialize)]
pub struct Status {
    pub database: String,
    pub embeddings: String,
    #[serde(skip)]
    pub vector_ready: bool,
}

pub struct KnowledgeStore {
    settings: Arc<Settings>,
    http: reqwest::Client,
    db: Mutex<Option<Client>>,
    status: StdMutex<Status>,
}

impl KnowledgeStore {
    pub fn new(settings: Arc<Settings>) -> Self {
        let enabled = settings.pg.is_some();
        KnowledgeStore {
            http: reqwest::Client::builder().timeout(Duration::from_secs(60)).build().expect("HTTP client"),
            db: Mutex::new(None),
            status: StdMutex::new(Status {
                database: if enabled { "connecting" } else { "disabled" }.into(),
                embeddings: if enabled { "pending" } else { "not used" }.into(),
                vector_ready: false,
            }),
            settings,
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().expect("status lock").clone()
    }

    fn set_status(&self, database: Option<&str>, embeddings: Option<&str>, vector_ready: Option<bool>) {
        let mut s = self.status.lock().expect("status lock");
        if let Some(d) = database {
            s.database = d.into();
        }
        if let Some(e) = embeddings {
            s.embeddings = e.into();
        }
        if let Some(v) = vector_ready {
            s.vector_ready = v;
        }
    }

    /// Embed on the CPU: `num_gpu = 0` keeps nomic-embed-text out of VRAM entirely.
    pub async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f64>>, String> {
        let s = &self.settings;
        let body = json!({"model": s.embed_model, "input": texts, "keep_alive": "30m", "options": {"num_gpu": 0}});
        let resp = self
            .http
            .post(format!("{}/api/embed", s.ollama_url))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("embed request failed: {}", e.without_url()))?
            .error_for_status()
            .map_err(|e| format!("embed error: {}", e.without_url()))?;
        let v: Value = resp.json().await.map_err(|e| format!("embed response: {}", e.without_url()))?;
        serde_json::from_value(v["embeddings"].clone()).map_err(|e| format!("embed response: {e}"))
    }

    async fn connect(&self) -> Result<Client, String> {
        let pg = self.settings.pg.as_ref().ok_or("database disabled")?;
        let mut cfg = tokio_postgres::Config::new();
        cfg.host(&pg.host)
            .port(pg.port)
            .user(&pg.user)
            .password(&pg.password)
            .dbname(&pg.dbname)
            .connect_timeout(Duration::from_secs(5));
        let (client, connection) = cfg.connect(NoTls).await.map_err(|e| format!("connect: {e}"))?;
        tokio::spawn(async move {
            if let Err(e) = connection.await {
                tracing::warn!("postgres connection closed: {e}");
            }
        });
        Ok(client)
    }

    /// Run `f` with a live client, reconnecting if needed. Drops the client on error.
    async fn with_client<T>(
        &self,
        f: impl AsyncFnOnce(&Client) -> Result<T, tokio_postgres::Error>,
    ) -> Result<T, String> {
        let mut guard = self.db.lock().await;
        if guard.as_ref().is_none_or(|c| c.is_closed()) {
            *guard = Some(self.connect().await?);
        }
        let client = guard.as_ref().expect("client present");
        match f(client).await {
            Ok(v) => Ok(v),
            Err(e) => {
                *guard = None;
                Err(e.to_string())
            }
        }
    }

    /// Create the schema and embed the playbook. Retries while Postgres or Ollama start up.
    pub async fn setup(&self) {
        if self.settings.pg.is_none() {
            return;
        }
        let dim = self.settings.embed_dim;
        for attempt in 1..=30 {
            match self.try_setup(dim).await {
                Ok(()) => {
                    let label = format!("{} on CPU (num_gpu=0)", self.settings.embed_model);
                    self.set_status(Some("connected"), Some(&label), Some(true));
                    tracing::info!("knowledge store ready: {} playbook rules embedded", PLAYBOOK.len());
                    return;
                }
                Err(e) => {
                    tracing::warn!("knowledge setup attempt {attempt} failed: {e}");
                    let db = if self.status().database == "connected" { None } else { Some("unavailable, retrying") };
                    self.set_status(db, Some("unavailable, keyword fallback"), Some(false));
                    tokio::time::sleep(Duration::from_secs(10)).await;
                }
            }
        }
        tracing::error!("knowledge store setup gave up; using keyword retrieval");
    }

    async fn try_setup(&self, dim: usize) -> Result<(), String> {
        let ddl = format!(
            "CREATE EXTENSION IF NOT EXISTS vector;
             CREATE TABLE IF NOT EXISTS playbook_rules (
               id text PRIMARY KEY, title text NOT NULL, body text NOT NULL, embedding vector({dim}));
             CREATE TABLE IF NOT EXISTS dispatch_decisions (
               id bigserial PRIMARY KEY, created_at timestamptz NOT NULL DEFAULT now(), run_id text,
               sim_time_s double precision, triggers jsonb, telemetry jsonb, rules jsonb, decision jsonb,
               latency_ms integer, error text);
             CREATE TABLE IF NOT EXISTS telemetry_snapshots (
               id bigserial PRIMARY KEY, created_at timestamptz NOT NULL DEFAULT now(), run_id text, mode text,
               sim_time_s double precision, kpis jsonb);"
        );
        self.with_client(async |c| c.batch_execute(&ddl).await).await?;
        self.set_status(Some("connected"), None, None);

        let docs: Vec<String> = PLAYBOOK.iter().map(|(_, t, b)| format!("search_document: {t}. {b}")).collect();
        let vectors = self.embed(&docs).await?;
        for ((id, title, body), vec) in PLAYBOOK.iter().zip(vectors) {
            let literal = vector_literal(&vec);
            self.with_client(async |c| {
                c.execute(
                    "INSERT INTO playbook_rules (id, title, body, embedding) VALUES ($1, $2, $3, $4::text::vector)
                     ON CONFLICT (id) DO UPDATE SET title = EXCLUDED.title, body = EXCLUDED.body,
                     embedding = EXCLUDED.embedding",
                    &[id, title, body, &literal],
                )
                .await
            })
            .await?;
        }
        Ok(())
    }

    pub async fn search(&self, query: &str, k: usize) -> Vec<Rule> {
        if self.status().vector_ready {
            match self.vector_search(query, k).await {
                Ok(rules) => return rules,
                Err(e) => tracing::warn!("vector search failed, using keyword fallback: {e}"),
            }
        }
        keyword_search(query, k)
    }

    async fn vector_search(&self, query: &str, k: usize) -> Result<Vec<Rule>, String> {
        let vectors = self.embed(&[format!("search_query: {query}")]).await?;
        let literal = vector_literal(vectors.first().ok_or("no embedding returned")?);
        let limit = k as i64;
        let rows = self
            .with_client(async |c| {
                c.query(
                    "SELECT id, title, body FROM playbook_rules WHERE embedding IS NOT NULL
                     ORDER BY embedding <=> $1::text::vector LIMIT $2",
                    &[&literal, &limit],
                )
                .await
            })
            .await?;
        Ok(rows.iter().map(|r| Rule { id: r.get(0), title: r.get(1), body: r.get(2), via: "pgvector" }).collect())
    }

    /// Store one LLM round trip: what it saw, what it retrieved, what it decided and what was applied.
    pub async fn log_decision(&self, run_id: &str, request: &DispatchRequest, rules: &[Rule], entry: &DecisionEntry) {
        if self.status().database != "connected" {
            return;
        }
        let sim_time_s = request.requested_at_s;
        let telemetry = &request.telemetry;
        let triggers = json!(request.triggers);
        let rule_ids = json!(rules.iter().map(|r| r.id.clone()).collect::<Vec<_>>());
        let decision = &json!(entry);
        let latency = entry.latency_ms.min(i32::MAX as u64) as i32;
        let error = entry.error.clone();
        let result = self
            .with_client(async |c| {
                c.execute(
                    "INSERT INTO dispatch_decisions (run_id, sim_time_s, triggers, telemetry, rules, decision,
                     latency_ms, error) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    &[&run_id, &sim_time_s, &triggers, telemetry, &rule_ids, decision, &latency, &error],
                )
                .await
            })
            .await;
        if let Err(e) = result {
            tracing::warn!("could not log decision: {e}");
        }
    }

    pub async fn log_snapshot(&self, run_id: &str, mode: &str, sim_time_s: f64, kpis: &Value) {
        if self.status().database != "connected" {
            return;
        }
        let result = self
            .with_client(async |c| {
                c.execute(
                    "INSERT INTO telemetry_snapshots (run_id, mode, sim_time_s, kpis) VALUES ($1, $2, $3, $4)",
                    &[&run_id, &mode, &sim_time_s, kpis],
                )
                .await
            })
            .await;
        if let Err(e) = result {
            tracing::warn!("could not log snapshot: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_fallback_finds_jam_rules() {
        let rules = keyword_search("eastbound jam Sapporo 10th Khoroolol", 3);
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0].id, "jam-eastbound-west");
    }

    #[test]
    fn vector_literal_format() {
        assert_eq!(vector_literal(&[0.5, -1.0]), "[0.500000,-1.000000]");
    }
}
