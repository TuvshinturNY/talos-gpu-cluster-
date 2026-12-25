//! Ollama client and prompts for mode C.
//!
//! Three prompt/schema generations live side by side so they can be compared on equal terms:
//!
//! * `actions-v1`: the original per-bus actions with a static schema (baseline v1).
//! * `actions` (v2): per-bus actions with a schema built for each request. Only buses in service
//!   can be named, every action type carries its own required fields, the standby action exists
//!   only while a standby bus is left, and at most two actions fit. Invalid actions cannot be
//!   generated at all; the safety check in `controllers` stays as the backstop.
//! * `policy`: the LLM no longer touches individual buses. It sets the rule controller's two
//!   parameters (hold target and maximum hold) for a regime, with a validity window, and may
//!   release a standby bus. The rule keeps sole authority over holds.
//!
//! Ollama enforces the schema while generating (`format`). Verified on Ollama 0.40.22: `enum`,
//! `anyOf` of objects, `required`, `maxItems` and key order are all honoured, even under
//! adversarial prompts. At temperature 0 a JSON grammar can let the model emit only whitespace until the
//! token cap; the v2 prompts therefore ask for one line of compact JSON, which fixed it (4/4 vs 0/4).

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::{LlmMode, Settings};
use crate::controllers::DispatchRequest;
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

fn no_move() -> String {
    "NONE".into()
}

/// Policy-mode answer: parameters for the rule controller, plus an optional standby release.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Policy {
    pub regime: String,
    pub hold_target_pct: i64,
    pub max_hold_s: i64,
    pub standby: String, // "NONE" or a terminal key
    /// policy-v3: "NONE", "SHORT_TURN" or "EXPRESS"; the rule picks the bus.
    #[serde(default = "no_move", rename = "move")]
    pub mv: String,
    pub valid_min: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Decision {
    pub assessment: String,
    pub actions: Vec<Action>,
    pub policy: Option<Policy>,
}

#[derive(Clone, Debug)]
pub struct DispatchResult {
    pub decision: Option<Decision>,
    pub latency_ms: u64,
    pub raw: String,
    pub error: Option<String>,
    pub output_tokens: Option<u64>,
    /// Ollama's own timing split: prompt tokens processed, and milliseconds spent reading vs writing.
    pub prompt_tokens: Option<u64>,
    pub prompt_ms: Option<u64>,
    pub output_ms: Option<u64>,
}

/// What the schema for one request may allow, taken from the simulation at request time.
#[derive(Clone, Debug)]
pub struct RequestContext {
    pub mode: LlmMode,
    pub bus_ids: Vec<String>,
    pub standby_available: usize,
    /// Moves possible right now (policy-v3).
    pub moves: Vec<&'static str>,
}

pub const TERMINALS: [&str; 2] = ["TAVAN_SHAR", "OFFICERS_PALACE"];
pub const HOLD_SECONDS_V2: [i64; 3] = [30, 60, 90];
pub const POLICY_REGIMES: [&str; 3] = ["normal", "jam", "recovery"];
pub const POLICY_HOLD_TARGETS: [i64; 4] = [60, 70, 80, 90];
pub const POLICY_MAX_HOLDS: [i64; 4] = [60, 90, 120, 180];
pub const POLICY_VALID_MIN: [i64; 3] = [5, 10, 15];

pub fn prompt_version(mode: LlmMode) -> &'static str {
    match mode {
        LlmMode::ActionsV1 => "actions-v1",
        LlmMode::Actions => "actions-v2",
        LlmMode::Policy => "policy-v1",
        LlmMode::PolicyV2 => "policy-v2",
        LlmMode::PolicyV3 => "policy-v3",
        LlmMode::Placebo => "placebo",
    }
}

// ------------------------------------------------------------------------------------- schemas

/// v1 schema, unchanged, so baseline runs stay comparable.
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

fn variant(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required})
}

/// v2 actions schema for one request: every action is a complete object with its own required
/// fields, ids come from the buses in service, and standby exists only while one is left.
pub fn actions_schema(ctx: &RequestContext) -> Value {
    let ids = &ctx.bus_ids;
    let mut variants = vec![
        variant(
            json!({"action": {"type": "string", "enum": ["HOLD_AT_STOP"]},
                   "bus_id": {"type": "string", "enum": ids},
                   "seconds": {"type": "integer", "enum": HOLD_SECONDS_V2}}),
            &["action", "bus_id", "seconds"],
        ),
        variant(
            json!({"action": {"type": "string", "enum": ["EXPRESS_SKIP"]},
                   "bus_id": {"type": "string", "enum": ids},
                   "stops": {"type": "integer", "enum": [1, 2]}}),
            &["action", "bus_id", "stops"],
        ),
        variant(
            json!({"action": {"type": "string", "enum": ["SHORT_TURN"]}, "bus_id": {"type": "string", "enum": ids}}),
            &["action", "bus_id"],
        ),
        variant(json!({"action": {"type": "string", "enum": ["NO_ACTION"]}}), &["action"]),
    ];
    if ctx.standby_available > 0 {
        variants.insert(
            3,
            variant(
                json!({"action": {"type": "string", "enum": ["DISPATCH_STANDBY"]},
                       "terminal": {"type": "string", "enum": TERMINALS}}),
                &["action", "terminal"],
            ),
        );
    }
    json!({
        "type": "object",
        "properties": {
            "a_why": {"type": "string", "maxLength": 160},
            "b_actions": {"type": "array", "minItems": 1, "maxItems": 2, "items": {"anyOf": variants}}
        },
        "required": ["a_why", "b_actions"]
    })
}

/// Policy schema: settings come from short lists; standby release only while one is left.
pub fn policy_schema(ctx: &RequestContext) -> Value {
    let mut standby: Vec<&str> = vec!["NONE"];
    if ctx.standby_available > 0 {
        standby.extend(TERMINALS);
    }
    json!({
        "type": "object",
        "properties": {
            "a_why": {"type": "string", "maxLength": 160},
            "b_regime": {"type": "string", "enum": POLICY_REGIMES},
            "c_hold_target_pct": {"type": "integer", "enum": POLICY_HOLD_TARGETS},
            "d_max_hold_s": {"type": "integer", "enum": POLICY_MAX_HOLDS},
            "e_standby": {"type": "string", "enum": standby},
            "f_valid_min": {"type": "integer", "enum": POLICY_VALID_MIN}
        },
        "required": ["a_why", "b_regime", "c_hold_target_pct", "d_max_hold_s", "e_standby", "f_valid_min"]
    })
}

/// Policy-v2 schema: the same choices with short keys and no free text, so the answer is about
/// 30 tokens instead of 54. `regime` comes first as a one-word classification step.
pub fn policy_v2_schema(ctx: &RequestContext) -> Value {
    let mut standby: Vec<&str> = vec!["NONE"];
    if ctx.standby_available > 0 {
        standby.extend(TERMINALS);
    }
    json!({
        "type": "object",
        "properties": {
            "regime": {"type": "string", "enum": POLICY_REGIMES},
            "hold": {"type": "integer", "enum": POLICY_HOLD_TARGETS},
            "max": {"type": "integer", "enum": POLICY_MAX_HOLDS},
            "standby": {"type": "string", "enum": standby},
            "mins": {"type": "integer", "enum": POLICY_VALID_MIN}
        },
        "required": ["regime", "hold", "max", "standby", "mins"]
    })
}

/// Policy-v3 schema: v2 plus a move, offered only when a bus fits it right now.
pub fn policy_v3_schema(ctx: &RequestContext) -> Value {
    let mut s = policy_v2_schema(ctx);
    let moves: Vec<&str> = if ctx.moves.is_empty() { vec!["NONE"] } else { ctx.moves.clone() };
    s["properties"]["move"] = json!({"type": "string", "enum": moves});
    s["required"] = json!(["regime", "hold", "max", "standby", "move", "mins"]);
    s
}
pub fn schema_for(ctx: &RequestContext) -> Value {
    match ctx.mode {
        LlmMode::ActionsV1 | LlmMode::Placebo => decision_schema(),
        LlmMode::Actions => actions_schema(ctx),
        LlmMode::Policy => policy_schema(ctx),
        LlmMode::PolicyV2 => policy_v2_schema(ctx),
        LlmMode::PolicyV3 => policy_v3_schema(ctx),
    }
}

// ------------------------------------------------------------------------------------- prompts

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

pub const SYSTEM_PROMPT_ACTIONS_V2: &str = "\
You supervise buses on a simulated route along Peace Avenue, Ulaanbaatar, at {temp} °C. Buses loop eastbound \
from Tavan Shar to Officers' Palace and back westbound.

A rule already holds every bus at its stop until the bus ahead is far enough away. Do not repeat its work. \
Intervene only for what the rule cannot fix: an active jam, a gap much larger than the target headway, or a \
bunch of three or more buses.

Actions (one or two; NO_ACTION is the right answer most of the time):
- HOLD_AT_STOP: only for a bus directly behind another inside a bunch. Never for a bus with a large gap ahead.
- EXPRESS_SKIP: the lead bus of a bunch skips stops to close the gap ahead; the bus behind serves them.
- SHORT_TURN: a bus under half full turns back to fill a large gap in the other direction.
- DISPATCH_STANDBY: put a standby bus into the largest gap, at the terminal where that gap starts. Standby \
buses are scarce: while a jam is active, keep at least one in reserve.
- NO_ACTION: the service is recovering or the rule is coping.

Waits over {freeze} minutes at this temperature are a health risk. Your actions apply about a minute after \
the telemetry was taken.
Write a_why first, at most 15 words, then b_actions.
Answer with one line of compact JSON, no line breaks.";

pub const SYSTEM_PROMPT_POLICY: &str = "\
You tune the dispatch policy for a simulated bus route along Peace Avenue, Ulaanbaatar, at {temp} °C.

A rule controller acts every second. At each stop it holds a bus until the bus ahead is at least \
hold_target_pct percent of the target headway away, but never longer than max_hold_s. You choose these two \
settings for the next few minutes, and whether to release a standby bus now.

Guidance:
- normal: buses roughly evenly spaced. Use hold_target_pct 80 and max_hold_s 180, the defaults.
- jam: traffic is stalled. Holding buses behind a jam only spreads the delay. Use a low hold target (60-70) \
and a short maximum hold (60-90).
- recovery: after a jam the buses arrive in bunches. Use a high hold target (80-90) to space them out again, \
maximum hold 120-180.
- Standby buses are scarce (standby_buses_left). Release one only into a gap more than twice the target \
headway, at the terminal where that gap starts, and keep one in reserve while a jam is active. Otherwise NONE.
- valid_min: how long the settings stay in force before reverting to the defaults.

Waits over {freeze} minutes at this temperature are a health risk.
Write a_why first, at most 15 words, then the settings.
Answer with one line of compact JSON, no line breaks.";

/// Guidance comes from counterfactual diagnosis (results/2026-12-15-policy-diagnosis): every policy
/// option was played out for 15 simulated minutes from the states the LLM saw, scoring waiting at
/// stops plus time riders spend on held buses.
pub const SYSTEM_PROMPT_POLICY_V2: &str = "\
You set the dispatch policy for a simulated bus route along Peace Avenue, Ulaanbaatar, at {temp} °C.

A rule controller acts every second. At each stop it holds a bus until the bus ahead is at least `hold` percent \
of the target headway away, but never longer than `max` seconds. Holding evens out waits at stops, but it delays \
every rider on the held bus.

Evidence from 280 simulated decisions (each option played out for 15 minutes, counting waiting at stops plus \
time on held buses):
- Light holding was best almost everywhere: hold 60 with max 60 was best in 239 of 280 cases, in jams and in \
recovery alike. A hold of 90 and long holds (120-180 s) were the most costly choices.
- Releasing a standby bus as soon as one is available was best in 120 of 121 cases, also during a jam. Release \
it at the terminal where the largest gap starts.
- Choose other settings only when the telemetry shows something these cases did not cover.

regime: normal, jam or recovery, describing the current situation. mins: how long the settings stay in force.
Waits over {freeze} minutes at this temperature are a health risk.
Answer with one line of compact JSON, no line breaks.";

/// Policy-v3: no evidence from the short-horizon diagnosis (it was biased). The telemetry now carries
/// today's incidents and the day/time traffic-pattern knowledge base, so the model can prepare for
/// what usually happens next. This is the prompt that judge labels are written for (`train.jsonl`).
pub const SYSTEM_PROMPT_POLICY_V3: &str = "\
You set the dispatch policy for a simulated bus route along Peace Avenue, Ulaanbaatar, at {temp} °C.

A rule controller acts every second. At each stop it holds a bus until the bus ahead is at least `hold` percent \
of the target headway away, but never longer than `max` seconds. Holding evens out waits at stops, but it delays \
every rider on the held bus. Your settings stay in force for `mins` minutes, then revert to hold 80, max 180.
standby: put one standby bus into service now at a terminal, or NONE. Standby buses are scarce and cannot be recalled.
move: SHORT_TURN turns the last bus of the largest bunch back at its next stop to fill the other direction (its riders \
change buses); EXPRESS lets the lead bus of the largest bunch skip its next stops; NONE otherwise. Only moves that \
fit right now are offered.

The telemetry lists what is happening now (incidents_now) and what usually happens on this day and hour \
(usual_next_hour, with how often it happens). Prepare for it: a jam bunches the buses behind it and later leaves a \
gap in the other direction; a crowd at a stop needs capacity there.
regime: normal, jam or recovery. Waits over {freeze} minutes at this temperature are a health risk.
Answer with one line of compact JSON, no line breaks.";

pub fn system_prompt(settings: &Settings, mode: LlmMode) -> String {
    let template = match mode {
        LlmMode::ActionsV1 | LlmMode::Placebo => SYSTEM_PROMPT,
        LlmMode::Actions => SYSTEM_PROMPT_ACTIONS_V2,
        LlmMode::Policy => SYSTEM_PROMPT_POLICY,
        LlmMode::PolicyV2 => SYSTEM_PROMPT_POLICY_V2,
        LlmMode::PolicyV3 => SYSTEM_PROMPT_POLICY_V3,
    };
    template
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

// ------------------------------------------------------------------------------------- parsing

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

/// Parse the model's reply for the given mode. Invalid individual actions are dropped, not fatal.
pub fn parse_decision(content: &str, mode: LlmMode) -> Result<Decision, String> {
    let data: Value = serde_json::from_str(&strip_think(content)).map_err(|e| format!("invalid JSON: {e}"))?;
    let text = |key: &str| -> String { data[key].as_str().unwrap_or_default().chars().take(600).collect() };
    let actions_from = |key: &str| -> Vec<Action> {
        data[key]
            .as_array()
            .map(|items| items.iter().filter_map(|item| serde_json::from_value::<Action>(item.clone()).ok()).collect())
            .unwrap_or_default()
    };
    match mode {
        LlmMode::ActionsV1 | LlmMode::Placebo => {
            Ok(Decision { assessment: text("assessment"), actions: actions_from("actions"), policy: None })
        }
        LlmMode::Actions => {
            Ok(Decision { assessment: text("a_why"), actions: actions_from("b_actions"), policy: None })
        }
        LlmMode::Policy => {
            let int = |key: &str| data[key].as_i64().ok_or_else(|| format!("missing {key}"));
            let policy = Policy {
                regime: data["b_regime"].as_str().ok_or("missing b_regime")?.to_string(),
                hold_target_pct: int("c_hold_target_pct")?,
                max_hold_s: int("d_max_hold_s")?,
                standby: data["e_standby"].as_str().unwrap_or("NONE").to_string(),
                valid_min: int("f_valid_min")?,
                mv: "NONE".into(),
            };
            Ok(Decision { assessment: text("a_why"), actions: Vec::new(), policy: Some(policy) })
        }
        LlmMode::PolicyV2 | LlmMode::PolicyV3 => {
            let int = |key: &str| data[key].as_i64().ok_or_else(|| format!("missing {key}"));
            let policy = Policy {
                regime: data["regime"].as_str().ok_or("missing regime")?.to_string(),
                hold_target_pct: int("hold")?,
                max_hold_s: int("max")?,
                standby: data["standby"].as_str().unwrap_or("NONE").to_string(),
                valid_min: int("mins")?,
                mv: data["move"].as_str().unwrap_or("NONE").to_string(),
            };
            Ok(Decision { assessment: String::new(), actions: Vec::new(), policy: Some(policy) })
        }
    }
}

// ------------------------------------------------------------------------------------- client

struct Timing {
    output_tokens: Option<u64>,
    prompt_tokens: Option<u64>,
    prompt_ms: Option<u64>,
    output_ms: Option<u64>,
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

    /// Request body for one decision. Exposed for tests and offline replay.
    pub fn request_body(&self, request: &DispatchRequest, rules: &[Rule]) -> Value {
        let s = &self.settings;
        let mode = request.context.mode;
        // Cap output well above the schema's maximum. keep_alive stays at 30 minutes: Ollama 0.40 runs
        // llama-server, whose host-RAM prompt cache (8 GiB by default) is only freed when the model unloads.
        // With keep_alive -1 it grew to about 12 GB on a 16 GB machine during a 120-run evaluation.
        let num_predict = match mode {
            LlmMode::Policy => 160,
            LlmMode::PolicyV2 | LlmMode::PolicyV3 => 64,
            LlmMode::Actions => 220,
            _ => 512,
        };
        json!({
            "model": s.llm_model,
            "stream": false,
            "think": false,
            "format": schema_for(&request.context),
            "keep_alive": "30m",
            // num_ctx is not set on purpose: a per-request context size different from the server's
            // OLLAMA_CONTEXT_LENGTH would force a model reload.
            "options": {"temperature": 0, "seed": s.seed, "num_predict": num_predict},
            "messages": [
                {"role": "system", "content": system_prompt(s, mode)},
                {"role": "user", "content": user_message(&request.telemetry, rules)},
            ],
        })
    }

    /// Ask Ollama to unload the model now, which frees its runner's host-RAM prompt cache.
    pub async fn unload(&self) {
        let s = &self.settings;
        let body = json!({"model": s.llm_model, "keep_alive": 0});
        let _ = self.http.post(format!("{}/api/generate", s.ollama_url)).json(&body).send().await;
    }

    pub async fn decide(&self, request: &DispatchRequest, rules: &[Rule]) -> DispatchResult {
        let s = &self.settings;
        let mode = request.context.mode;
        let body = self.request_body(request, rules);
        let started = Instant::now();
        let result = async {
            let resp = self
                .http
                .post(format!("{}/api/chat", s.ollama_url))
                .json(&body)
                .send()
                .await
                // `without_url`: this text is served by /api/state and must not reveal internal addresses.
                .map_err(|e| format!("request failed: {}", e.without_url()))?
                .error_for_status()
                .map_err(|e| format!("Ollama error: {}", e.without_url()))?;
            let reply: Value = resp.json().await.map_err(|e| format!("invalid response: {}", e.without_url()))?;
            let content = reply["message"]["content"].as_str().unwrap_or_default().to_string();
            let timing = Timing {
                output_tokens: reply["eval_count"].as_u64(),
                prompt_tokens: reply["prompt_eval_count"].as_u64(),
                prompt_ms: reply["prompt_eval_duration"].as_u64().map(|ns| ns / 1_000_000),
                output_ms: reply["eval_duration"].as_u64().map(|ns| ns / 1_000_000),
            };
            let decision = parse_decision(&content, mode)?;
            Ok::<_, String>((decision, content, timing))
        }
        .await;
        let latency_ms = started.elapsed().as_millis() as u64;
        match result {
            Ok((decision, raw, t)) => DispatchResult {
                decision: Some(decision),
                latency_ms,
                raw,
                error: None,
                output_tokens: t.output_tokens,
                prompt_tokens: t.prompt_tokens,
                prompt_ms: t.prompt_ms,
                output_ms: t.output_ms,
            },
            Err(e) => DispatchResult {
                decision: None,
                latency_ms,
                raw: String::new(),
                error: Some(e.chars().take(300).collect()),
                output_tokens: None,
                prompt_tokens: None,
                prompt_ms: None,
                output_ms: None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(mode: LlmMode, standby: usize) -> RequestContext {
        RequestContext {
            mode,
            bus_ids: vec!["B01".into(), "B02".into()],
            standby_available: standby,
            moves: vec!["NONE"],
        }
    }

    #[test]
    fn v1_parsing_drops_invalid_actions_and_think_blocks() {
        let ok =
            parse_decision(r#"{"assessment":"a","actions":[{"action":"NO_ACTION","reason":"x"}]}"#, LlmMode::ActionsV1)
                .unwrap();
        assert_eq!(ok.actions.len(), 1);
        let bad = parse_decision(
            r#"<think>hmm</think>{"assessment":"a","actions":[{"action":"FLY","reason":"x"}]}"#,
            LlmMode::ActionsV1,
        )
        .unwrap();
        assert_eq!(bad.actions.len(), 0);
        assert!(parse_decision("not json", LlmMode::ActionsV1).is_err());
    }

    #[test]
    fn actions_schema_tracks_state() {
        let with = actions_schema(&ctx(LlmMode::Actions, 1)).to_string();
        let without = actions_schema(&ctx(LlmMode::Actions, 0)).to_string();
        assert!(with.contains("DISPATCH_STANDBY") && !without.contains("DISPATCH_STANDBY"));
        assert!(with.contains(r#""enum":["B01","B02"]"#));
    }

    #[test]
    fn policy_schema_and_parsing() {
        let none_left = policy_schema(&ctx(LlmMode::Policy, 0)).to_string();
        assert!(none_left.contains(r#""enum":["NONE"]"#));
        let d = parse_decision(
            r#"{"a_why":"jam west","b_regime":"jam","c_hold_target_pct":60,"d_max_hold_s":90,"e_standby":"NONE","f_valid_min":10}"#,
            LlmMode::Policy,
        )
        .unwrap();
        assert_eq!(d.policy.unwrap().hold_target_pct, 60);
    }

    #[test]
    fn prompts_fill_placeholders() {
        for mode in [LlmMode::ActionsV1, LlmMode::Actions, LlmMode::Policy] {
            let p = system_prompt(&Settings::default(), mode);
            assert!(p.contains("-30 °C") && !p.contains('{'), "{mode}");
        }
    }
}
