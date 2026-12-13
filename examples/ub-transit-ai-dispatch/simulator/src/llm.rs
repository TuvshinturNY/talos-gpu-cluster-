//! Ollama client for mode C's dispatch decisions.
//!
//! The LLM gets compact telemetry plus retrieved playbook rules and must answer with JSON
//! matching [`decision_schema`]. Ollama enforces the schema while generating (`format`), serde
//! checks it again, and `LlmAssisted::apply` validates each action against the live
//! simulation before anything happens.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::Settings;
use crate::knowledge::Rule;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActionName {
    HoldAtStop,
    ExpressSkip,
    ShortTurn,
    DispatchStandby,
    NoAction,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Action {
    pub action: ActionName,
    #[serde(default)]
    pub bus_id: Option<String>,
    #[serde(default)]
    pub seconds: Option<i64>,
    #[serde(default)]
    pub stops: Option<i64>,
    #[serde(default)]
    pub terminal: Option<String>,
    #[serde(default)]
    pub reason: String,
}

impl Action {
    pub fn new(action: ActionName) -> Self {
        Action { action, bus_id: None, seconds: None, stops: None, terminal: None, reason: String::new() }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Decision {
    pub assessment: String,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug)]
pub struct DispatchResult {
    pub decision: Option<Decision>,
    pub latency_ms: u64,
    pub raw: String,
    pub error: Option<String>,
}

/// Passed to Ollama as `format`. Only keywords that Ollama's grammar conversion supports;
/// numeric limits are enforced in code instead.
pub fn decision_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "assessment": {"type": "string"},
            "actions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string",
                                   "enum": ["HOLD_AT_STOP", "EXPRESS_SKIP", "SHORT_TURN", "DISPATCH_STANDBY", "NO_ACTION"]},
                        "bus_id": {"type": "string"},
                        "seconds": {"type": "integer"},
                        "stops": {"type": "integer"},
                        "terminal": {"type": "string", "enum": ["TAVAN_SHAR", "OFFICERS_PALACE"]},
                        "reason": {"type": "string"}
                    },
                    "required": ["action", "reason"]
                }
            }
        },
        "required": ["assessment", "actions"]
    })
}

pub const SYSTEM_PROMPT: &str = "\
You are the dispatch supervisor for a simulated bus route on Peace Avenue, Ulaanbaatar, during a {temp} °C \
winter morning rush. Buses loop eastbound from Tavan Shar to Officers' Palace and back westbound.

Goal: keep buses evenly spaced and keep every passenger's wait short. At this temperature a wait over {freeze} \
minutes is a health risk, so the longest wait matters more than the average.

A rule already holds each bus until the bus ahead is far enough away. You handle what that rule cannot: \
traffic jams, large gaps, bunches of several buses, and choosing between interventions.

Allowed actions (at most 3):
- HOLD_AT_STOP (bus_id, seconds 30-180): hold a bus at its current or next stop, overriding the rule once. \
Not for buses over 85% full.
- EXPRESS_SKIP (bus_id, stops 1-3): the bus passes its next stops without serving them, to close a large gap \
ahead. Best for the lead bus of a bunch, because the bus right behind serves those stops.
- SHORT_TURN (bus_id): the bus turns back at its next intermediate stop to fill a gap in the opposite \
direction. Riders on board must transfer, so only for buses under half full. At most one per 10 minutes.
- DISPATCH_STANDBY (terminal TAVAN_SHAR or OFFICERS_PALACE): a standby bus enters service at that terminal. \
Only if standby_available > 0. Pick the terminal at the start of the largest gap.
- NO_ACTION: when the service is recovering on its own.

Use only bus ids from the telemetry. Base every decision on the numbers given; do not invent data. \
Telemetry may be a minute or two old by the time your actions apply. Keep reasons under 20 words.
Answer with JSON only.";

pub fn system_prompt(settings: &Settings) -> String {
    SYSTEM_PROMPT
        .replace("{temp}", &format!("{:.0}", settings.outside_temp_c))
        .replace("{freeze}", &format!("{:.0}", settings.freeze_risk_wait_min))
}

pub fn user_message(telemetry: &Value, rules: &[Rule]) -> String {
    let mut out = format!("Telemetry:\n{telemetry}");
    if !rules.is_empty() {
        out.push_str("\n\nPlaybook rules retrieved for this situation (advisory):");
        for r in rules {
            out.push_str(&format!("\n- {}: {}", r.title, r.body));
        }
    }
    out
}

/// Remove any `<think>...</think>` block a reasoning model may still emit.
fn strip_think(content: &str) -> String {
    let mut s = content.to_string();
    while let (Some(a), Some(b)) = (s.find("<think>"), s.find("</think>")) {
        if b < a {
            break;
        }
        s.replace_range(a..b + "</think>".len(), "");
    }
    s.trim().to_string()
}

/// Parse the model's reply. Invalid individual actions are dropped, not fatal.
pub fn parse_decision(content: &str) -> Result<Decision, String> {
    let data: Value = serde_json::from_str(&strip_think(content)).map_err(|e| format!("invalid JSON: {e}"))?;
    let assessment: String = data["assessment"].as_str().unwrap_or_default().chars().take(600).collect();
    let actions = data["actions"]
        .as_array()
        .map(|items| items.iter().filter_map(|item| serde_json::from_value::<Action>(item.clone()).ok()).collect())
        .unwrap_or_default();
    Ok(Decision { assessment, actions })
}

pub struct Dispatcher {
    settings: Arc<Settings>,
    http: reqwest::Client,
}

impl Dispatcher {
    pub fn new(settings: Arc<Settings>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs_f64(settings.llm_timeout_s))
            .build()
            .expect("HTTP client");
        Dispatcher { settings, http }
    }

    pub async fn decide(&self, telemetry: &Value, rules: &[Rule]) -> DispatchResult {
        let s = &self.settings;
        let body = json!({
            "model": s.llm_model,
            "stream": false,
            "think": false,            // Qwen3 thinking would add tens of seconds per decision
            "format": decision_schema(),
            "keep_alive": "30m",
            // num_ctx is not set on purpose: a per-request context size different from the server's
            // OLLAMA_CONTEXT_LENGTH would force a model reload.
            "options": {"temperature": 0, "seed": s.seed},
            "messages": [
                {"role": "system", "content": system_prompt(s)},
                {"role": "user", "content": user_message(telemetry, rules)},
            ],
        });
        let started = Instant::now();
        let result = async {
            let resp = self
                .http
                .post(format!("{}/api/chat", s.ollama_url))
                .json(&body)
                .send()
                .await
                .map_err(|e| format!("request failed: {e}"))?
                .error_for_status()
                .map_err(|e| format!("Ollama error: {e}"))?;
            let reply: Value = resp.json().await.map_err(|e| format!("invalid response: {e}"))?;
            let content = reply["message"]["content"].as_str().unwrap_or_default().to_string();
            let decision = parse_decision(&content)?;
            Ok::<_, String>((decision, content))
        }
        .await;
        let latency_ms = started.elapsed().as_millis() as u64;
        match result {
            Ok((decision, raw)) => DispatchResult { decision: Some(decision), latency_ms, raw, error: None },
            Err(e) => DispatchResult {
                decision: None,
                latency_ms,
                raw: String::new(),
                error: Some(e.chars().take(300).collect()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_invalid_actions_and_think_blocks() {
        let ok = parse_decision(r#"{"assessment":"a","actions":[{"action":"NO_ACTION","reason":"x"}]}"#).unwrap();
        assert_eq!(ok.actions.len(), 1);
        let bad = parse_decision(r#"<think>hmm</think>{"assessment":"a","actions":[{"action":"FLY","reason":"x"}]}"#)
            .unwrap();
        assert_eq!(bad.actions.len(), 0);
        assert!(parse_decision("not json").is_err());
    }

    #[test]
    fn prompt_fills_placeholders() {
        let p = system_prompt(&Settings::default());
        assert!(p.contains("-30 °C") && p.contains("over 20 minutes") && !p.contains('{'));
    }
}
