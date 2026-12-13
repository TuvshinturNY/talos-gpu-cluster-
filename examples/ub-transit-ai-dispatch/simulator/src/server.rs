//! HTTP API, dashboard and the clock that drives the runner.
//!
//! GET  /               dashboard (static/index.html, embedded in the binary)
//! GET  /api/corridor   stop geometry
//! GET  /api/state      live state of all three modes
//! POST /api/reset      restart the run          (only if ALLOW_CONTROLS=true)
//! POST /api/jam        start the jam right now  (only if ALLOW_CONTROLS=true)
//! GET  /healthz        liveness/readiness

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use crate::config::Settings;
use crate::controllers::DispatchRequest;
use crate::knowledge::{KnowledgeStore, build_query};
use crate::llm::Dispatcher;
use crate::runner::Runner;

const INDEX_HTML: &str = include_str!("../static/index.html");
const MAX_CATCH_UP_S: f64 = 120.0; // simulated seconds to replay at most after a stall

#[derive(Clone)]
pub struct AppState {
    pub settings: Arc<Settings>,
    pub runner: Arc<Mutex<Runner>>,
    pub knowledge: Arc<KnowledgeStore>,
    pub dispatcher: Arc<Dispatcher>,
}

impl AppState {
    pub fn new(settings: Arc<Settings>) -> Self {
        AppState {
            runner: Arc::new(Mutex::new(Runner::new(settings.clone()))),
            knowledge: Arc::new(KnowledgeStore::new(settings.clone())),
            dispatcher: Arc::new(Dispatcher::new(settings.clone())),
            settings,
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(|| async { Html(INDEX_HTML) }))
        .route("/healthz", get(|| async { Json(json!({"ok": true})) }))
        .route("/api/corridor", get(corridor))
        .route("/api/state", get(api_state))
        .route("/api/reset", post(reset))
        .route("/api/jam", post(jam))
        .with_state(state)
}

async fn corridor(State(s): State<AppState>) -> Json<Value> {
    Json(s.runner.lock().expect("runner lock").corridor.to_json())
}

async fn api_state(State(s): State<AppState>) -> Json<Value> {
    let knowledge = s.knowledge.status();
    Json(s.runner.lock().expect("runner lock").state(knowledge))
}

fn controls_disabled() -> Response {
    (StatusCode::FORBIDDEN, Json(json!({"detail": "controls are disabled (ALLOW_CONTROLS=false)"}))).into_response()
}

async fn reset(State(s): State<AppState>) -> Response {
    if !s.settings.allow_controls {
        return controls_disabled();
    }
    let mut runner = s.runner.lock().expect("runner lock");
    runner.reset();
    Json(json!({"run_id": runner.run_id})).into_response()
}

async fn jam(State(s): State<AppState>) -> Response {
    if !s.settings.allow_controls {
        return controls_disabled();
    }
    s.runner.lock().expect("runner lock").inject_jam();
    Json(json!({"ok": true})).into_response()
}

/// Advance the simulation in real time at `SIM_SPEED` and hand LLM work to background tasks.
pub async fn run_clock(state: AppState) {
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last = Instant::now();
    let mut budget = 0.0f64;
    loop {
        ticker.tick().await;
        let now = Instant::now();
        budget = (budget + now.duration_since(last).as_secs_f64() * state.settings.sim_speed).min(MAX_CATCH_UP_S);
        last = now;

        let mut outputs = Vec::new();
        let run_id;
        {
            let mut runner = state.runner.lock().expect("runner lock");
            while budget >= 1.0 {
                budget -= 1.0;
                outputs.push(runner.step());
            }
            run_id = runner.run_id.clone();
        }
        for out in outputs {
            if let Some((generation, request)) = out.request {
                tokio::spawn(decide(state.clone(), generation, request));
            }
            for (mode, t, kpis) in out.snapshots {
                let (knowledge, run_id) = (state.knowledge.clone(), run_id.clone());
                tokio::spawn(async move {
                    knowledge.log_snapshot(&run_id, mode, t, &json!(kpis)).await;
                });
            }
        }
    }
}

/// One LLM round trip: retrieve rules, ask the model, apply the validated actions, log it.
async fn decide(state: AppState, generation: u64, request: DispatchRequest) {
    let rules = state.knowledge.search(&build_query(&request.telemetry), 3).await;
    let result = state.dispatcher.decide(&request.telemetry, &rules).await;
    let (entry, run_id) = {
        let mut runner = state.runner.lock().expect("runner lock");
        (runner.deliver(generation, &request, &result, &rules), runner.run_id.clone())
    };
    if let Some(entry) = entry {
        state.knowledge.log_decision(&run_id, &request, &rules, &entry).await;
    }
}
