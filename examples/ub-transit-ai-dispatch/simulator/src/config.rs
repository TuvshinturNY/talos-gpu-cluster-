//! Runtime settings, read once from environment variables.
//!
//! Every setting has a default that works on the reference cluster, so the container runs
//! without configuration. The database password arrives only through `PGPASSWORD` and is
//! never logged (this type deliberately does not implement `Debug`).

use std::env;
use std::fmt;

/// How mode C uses the LLM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LlmMode {
    /// Baseline v1: per-bus actions, static schema, original prompt.
    ActionsV1,
    /// Per-bus actions with a per-request schema (valid ids only, budgets enforced) and the v2 prompt.
    Actions,
    /// The LLM sets the rule controller's parameters and standby release, with a validity window.
    Policy,
    /// Policy with a compact answer (no free text) and guidance taken from counterfactual diagnosis.
    PolicyV2,
    /// Compact answer like v2, no diagnosis evidence; the telemetry carries incidents and the day/time
    /// traffic-pattern knowledge base. The target format for fine-tuning on judge labels.
    PolicyV3,
    /// Control arm for evaluation: random parameter changes at the same moments, no LLM.
    Placebo,
}

impl LlmMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "actions-v1" | "v1" => Some(LlmMode::ActionsV1),
            "actions" | "actions-v2" => Some(LlmMode::Actions),
            "policy" | "policy-v1" => Some(LlmMode::Policy),
            "policy-v2" => Some(LlmMode::PolicyV2),
            "policy-v3" => Some(LlmMode::PolicyV3),
            "placebo" => Some(LlmMode::Placebo),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            LlmMode::ActionsV1 => "actions-v1",
            LlmMode::Actions => "actions",
            LlmMode::Policy => "policy",
            LlmMode::PolicyV2 => "policy-v2",
            LlmMode::PolicyV3 => "policy-v3",
            LlmMode::Placebo => "placebo",
        }
    }
}

impl fmt::Display for LlmMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Which scenario a run plays (see `scenario`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScenarioKind {
    /// Monday 07:30 with one scheduled jam: the original demo.
    Classic,
    /// Day, time, recurring patterns and random incidents drawn from the seed.
    Varied,
}

impl ScenarioKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "classic" => Some(ScenarioKind::Classic),
            "varied" => Some(ScenarioKind::Varied),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Settings {
    // Simulation
    pub sim_speed: f64,        // simulated seconds per wall-clock second
    pub sim_duration_min: f64, // the run restarts after this many simulated minutes
    pub seed: u64,             // same seed for every mode: identical passenger arrivals
    pub scenario: ScenarioKind,
    pub outside_temp_c: f64,
    pub fleet_size: usize,
    pub standby_buses: usize,
    pub traffic_kmh: f64,  // free-flow average speed in traffic, before the cold penalty
    pub demand_scale: f64, // multiplies every passenger arrival rate
    pub jam_start_min: f64,
    pub jam_duration_min: f64,
    pub jam_speed_factor: f64,     // share of normal speed inside the jam
    pub freeze_risk_wait_min: f64, // illustrative threshold for dangerously long waits

    // LLM dispatcher (mode C)
    pub llm_enabled: bool,
    pub ollama_url: String,
    pub llm_model: String,
    pub llm_timeout_s: f64,
    pub llm_cooldown_s: f64, // simulated seconds between LLM requests
    pub llm_mode: LlmMode,

    // Embeddings + pgvector (optional; keyword retrieval otherwise)
    pub embed_model: String,
    pub embed_dim: usize,
    pub pg: Option<PgSettings>,

    // HTTP
    pub port: u16,
    pub allow_controls: bool, // enables the Restart and Start-jam buttons
}

#[derive(Clone)]
pub struct PgSettings {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub dbname: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            sim_speed: 20.0,
            sim_duration_min: 90.0,
            seed: 42,
            scenario: ScenarioKind::Classic,
            outside_temp_c: -30.0,
            fleet_size: 16,
            standby_buses: 2,
            traffic_kmh: 24.0,
            demand_scale: 1.0,
            jam_start_min: 8.0,
            jam_duration_min: 25.0,
            jam_speed_factor: 0.15,
            freeze_risk_wait_min: 20.0,
            llm_enabled: true,
            ollama_url: "http://ollama.ai.svc.cluster.local:11434".into(),
            llm_model: "qwen3:8b".into(),
            llm_timeout_s: 90.0,
            llm_cooldown_s: 180.0,
            llm_mode: LlmMode::Policy,
            embed_model: "nomic-embed-text".into(),
            embed_dim: 768,
            pg: None,
            port: 8080,
            allow_controls: true,
        }
    }
}

fn parse<T: std::str::FromStr>(name: &str, default: T) -> T {
    match env::var(name) {
        Ok(v) if !v.trim().is_empty() => v.trim().parse().unwrap_or_else(|_| {
            tracing::warn!("ignoring invalid value for {name}");
            default
        }),
        _ => default,
    }
}

fn flag(name: &str, default: bool) -> bool {
    match env::var(name) {
        Ok(v) if !v.trim().is_empty() => matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        _ => default,
    }
}

fn text(name: &str, default: &str) -> String {
    env::var(name).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

impl Settings {
    pub fn from_env() -> Self {
        let d = Settings::default();
        // libpq-style variables, so the same Secret/ConfigMap works for psql and for this app.
        let pg = env::var("PGHOST").ok().filter(|h| !h.is_empty()).map(|host| PgSettings {
            host,
            port: parse("PGPORT", 5432),
            user: text("PGUSER", "transit"),
            password: env::var("PGPASSWORD").unwrap_or_default(),
            dbname: text("PGDATABASE", "transit"),
        });
        Settings {
            sim_speed: parse("SIM_SPEED", d.sim_speed),
            sim_duration_min: parse("SIM_DURATION_MIN", d.sim_duration_min),
            seed: parse("SIM_SEED", d.seed),
            scenario: env::var("SCENARIO").ok().and_then(|v| ScenarioKind::parse(&v)).unwrap_or(d.scenario),
            outside_temp_c: parse("OUTSIDE_TEMP_C", d.outside_temp_c),
            fleet_size: parse("FLEET_SIZE", d.fleet_size),
            standby_buses: parse("STANDBY_BUSES", d.standby_buses),
            traffic_kmh: parse("TRAFFIC_KMH", d.traffic_kmh),
            demand_scale: parse("DEMAND_SCALE", d.demand_scale),
            jam_start_min: parse("JAM_START_MIN", d.jam_start_min),
            jam_duration_min: parse("JAM_DURATION_MIN", d.jam_duration_min),
            jam_speed_factor: parse("JAM_SPEED_FACTOR", d.jam_speed_factor),
            freeze_risk_wait_min: parse("FREEZE_RISK_WAIT_MIN", d.freeze_risk_wait_min),
            llm_enabled: flag("LLM_ENABLED", d.llm_enabled),
            ollama_url: text("OLLAMA_URL", &d.ollama_url).trim_end_matches('/').to_string(),
            llm_model: text("LLM_MODEL", &d.llm_model),
            llm_timeout_s: parse("LLM_TIMEOUT_S", d.llm_timeout_s),
            llm_cooldown_s: parse("LLM_COOLDOWN_S", d.llm_cooldown_s),
            llm_mode: env::var("LLM_MODE").ok().and_then(|v| LlmMode::parse(&v)).unwrap_or(d.llm_mode),
            embed_model: text("EMBED_MODEL", &d.embed_model),
            embed_dim: parse("EMBED_DIM", d.embed_dim),
            pg,
            port: parse("PORT", d.port),
            allow_controls: flag("ALLOW_CONTROLS", d.allow_controls),
        }
    }
}
