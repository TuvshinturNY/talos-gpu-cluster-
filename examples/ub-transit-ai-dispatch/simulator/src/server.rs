//! HTTP API, dashboard and the clock that drives the runner.
//!
//! GET  /               dashboard (static/index.html, embedded in the binary)
//! GET  /api/corridor   stop geometry
//! GET  /api/state      live state of all three modes
//! POST /api/reset      restart the run          (only if ALLOW_CONTROLS=true)
//! POST /api/jam        start the jam right now  (only if ALLOW_CONTROLS=true)
//! POST /api/speed?value=N  simulated seconds per second: 0 (pause), 5, 10, 20 or 40 (controls only)
//! GET  /static/vendor/leaflet.{js,css}  map library (Leaflet 1.9.4, BSD-2-Clause), embedded
//! GET  /healthz        liveness/readiness

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::compression::CompressionLayer;

use crate::config::Settings;
use crate::controllers::DispatchRequest;
use crate::knowledge::{KnowledgeStore, build_query};
use crate::llm::Dispatcher;
use crate::runner::Runner;

const INDEX_HTML: &str = include_str!("../static/index.html");
const LEAFLET_JS: &str = include_str!("../static/vendor/leaflet.js");
const LEAFLET_CSS: &str = include_str!("../static/vendor/leaflet.css");
/// The page needs its own inline script and styles, the API, and OpenStreetMap tiles. Nothing else.
const CSP: &str = "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data: https://tile.openstreetmap.org; connect-src 'self'; base-uri 'none'; form-action 'none'; \
     frame-ancestors 'none'";
const ALLOWED_SPEEDS: [f64; 5] = [0.0, 5.0, 10.0, 20.0, 40.0];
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
        .route("/api/speed", post(speed))
        .route("/static/vendor/leaflet.js", get(|| async { asset("text/javascript; charset=utf-8", LEAFLET_JS) }))
        .route("/static/vendor/leaflet.css", get(|| async { asset("text/css; charset=utf-8", LEAFLET_CSS) }))
        .with_state(state)
        .layer(middleware::from_fn(common_headers))
        .layer(CompressionLayer::new())
}

/// Security headers on every response, and a default cache policy where the handler set none.
async fn common_headers(request: Request, next: Next) -> Response {
    let cacheable = matches!(request.uri().path(), "/" | "/api/state" | "/api/corridor");
    let mut response = next.run(request).await;
    let ok = response.status() == StatusCode::OK;
    let h = response.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // Not `no-referrer`: OpenStreetMap's tile policy asks browsers to send one.
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
    h.insert("permissions-policy", HeaderValue::from_static("camera=(), geolocation=(), microphone=()"));
    // Browsers always revalidate; a shared cache (CDN) may reuse an answer for one second, so many
    // viewers cost the origin about as much as one.
    let default = if cacheable && ok { "public, max-age=0, s-maxage=1" } else { "no-store" };
    h.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static(default));
    response
}

async fn corridor(State(s): State<AppState>) -> Json<Value> {
    Json(s.runner.lock().expect("runner lock").corridor.to_json())
}

async fn api_state(State(s): State<AppState>) -> Json<Value> {
    let knowledge = s.knowledge.status();
    Json(s.runner.lock().expect("runner lock").state(knowledge))
}

fn asset(content_type: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "public, max-age=86400")], body).into_response()
}

#[derive(Deserialize)]
struct SpeedQuery {
    value: f64,
}

async fn speed(State(s): State<AppState>, Query(q): Query<SpeedQuery>) -> Response {
    if !s.settings.allow_controls {
        return controls_disabled();
    }
    if !ALLOWED_SPEEDS.contains(&q.value) {
        return (StatusCode::BAD_REQUEST, Json(json!({"detail": "value must be 0, 5, 10, 20 or 40"}))).into_response();
    }
    s.runner.lock().expect("runner lock").speed = q.value;
    Json(json!({"speed": q.value})).into_response()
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

/// Advance the simulation in real time at the current speed and hand LLM work to background tasks.
pub async fn run_clock(state: AppState) {
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last = Instant::now();
    let mut budget = 0.0f64;
    loop {
        ticker.tick().await;
        let now = Instant::now();
        let elapsed = now.duration_since(last).as_secs_f64();
        last = now;

        let mut outputs = Vec::new();
        let run_id;
        {
            let mut runner = state.runner.lock().expect("runner lock");
            budget = (budget + elapsed * runner.speed).min(MAX_CATCH_UP_S);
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
    let result = state.dispatcher.decide(&request, &rules).await;
    let (entry, run_id) = {
        let mut runner = state.runner.lock().expect("runner lock");
        (runner.deliver(generation, &request, &result, &rules), runner.run_id.clone())
    };
    if let Some(entry) = entry {
        state.knowledge.log_decision(&run_id, &request, &rules, &entry).await;
    }
}
