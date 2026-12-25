//! What a stranger on the internet can see and do when `ALLOW_CONTROLS=false`.

use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use ub_transit_sim::config::Settings;
use ub_transit_sim::server::{AppState, router, run_clock};

async fn serve(settings: Settings, clock: bool) -> String {
    let state = AppState::new(Arc::new(settings));
    if clock {
        tokio::spawn(run_clock(state.clone()));
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });
    base
}

#[tokio::test]
async fn controls_are_refused_and_headers_are_set() {
    let base = serve(Settings { allow_controls: false, llm_enabled: false, ..Settings::default() }, false).await;
    let http = reqwest::Client::new();
    for path in ["/api/reset", "/api/jam", "/api/speed?value=0"] {
        let r = http.post(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(r.status(), 403, "{path}");
        assert_eq!(r.headers()["cache-control"], "no-store");
    }
    let r = http.get(format!("{base}/api/state")).header("accept-encoding", "gzip").send().await.unwrap();
    let h = r.headers();
    assert_eq!(h["content-encoding"], "gzip");
    assert_eq!(h["cache-control"], "public, max-age=0, s-maxage=1");
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert!(h["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'none'"));
}

#[tokio::test]
async fn an_llm_outage_does_not_reveal_internal_addresses() {
    // Nothing listens on this port, so the first LLM call fails.
    let dead = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().to_string();
    let base = serve(
        Settings {
            ollama_url: format!("http://{dead}"),
            sim_speed: 120.0,
            allow_controls: false,
            ..Settings::default()
        },
        true,
    )
    .await;
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let body = reqwest::get(format!("{base}/api/state")).await.unwrap().text().await.unwrap();
        if body.contains("request failed") {
            assert!(!body.contains(&dead) && !body.contains("http://"), "internal address in public API");
            return;
        }
    }
    panic!("the LLM call never failed");
}
