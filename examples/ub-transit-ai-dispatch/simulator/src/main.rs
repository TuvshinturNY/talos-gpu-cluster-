//! `ub-transit-sim`            serve the dashboard and API (default)
//! `ub-transit-sim compare`    run all modes headless for one full run and print a table
//! `ub-transit-sim eval [--seeds N] [--first-seed S] [--variants b,judge,policy-v3,...] [--scenario classic|varied]
//!                     [--out DIR] [--diagnose]`
//!                             lockstep multi-seed evaluation against Ollama (see `eval.rs`)

use std::path::PathBuf;
use std::sync::Arc;

use ub_transit_sim::config::{ScenarioKind, Settings};
use ub_transit_sim::corridor::Corridor;
use ub_transit_sim::eval::{Variant, run_eval};
use ub_transit_sim::runner::{MODES, build_sims};
use ub_transit_sim::server::{AppState, router, run_clock};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_target(false).init();
    let settings = Arc::new(Settings::from_env());
    let args: Vec<String> = std::env::args().collect();

    match args.get(1).map(String::as_str) {
        Some("compare") => {
            compare(&settings);
            return;
        }
        Some("eval") => {
            let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
            let n: u64 = flag("--seeds").and_then(|v| v.parse().ok()).unwrap_or(20);
            let first: u64 = flag("--first-seed").and_then(|v| v.parse().ok()).unwrap_or(1);
            let variants: Vec<Variant> = flag("--variants")
                .unwrap_or_else(|| "a,b,actions-v1,actions,policy,placebo".into())
                .split(',')
                .filter_map(|v| {
                    let parsed = Variant::parse(v);
                    if parsed.is_none() {
                        eprintln!("ignoring unknown variant {v}");
                    }
                    parsed
                })
                .collect();
            let out = flag("--out").map(PathBuf::from);
            let seeds: Vec<u64> = (first..first + n).collect();
            let diagnose = args.iter().any(|a| a == "--diagnose");
            let mut s = (*settings).clone();
            if let Some(kind) = flag("--scenario").and_then(|v| ScenarioKind::parse(&v)) {
                s.scenario = kind;
            }
            let summary = run_eval(Arc::new(s), seeds, variants, out.as_deref(), diagnose).await;
            println!("\n{summary}");
            return;
        }
        _ => {}
    }

    let state = AppState::new(settings.clone());
    tokio::spawn(run_clock(state.clone()));
    let knowledge = state.knowledge.clone();
    tokio::spawn(async move { knowledge.setup().await });

    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], settings.port));
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind HTTP port");
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, router(state)).with_graceful_shutdown(shutdown_signal()).await.expect("HTTP server");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = terminate => {} }
}

/// Headless comparison. Mode C runs without the LLM here (it needs Ollama), so it shows the
/// rule fallback; run the server against Ollama to see LLM decisions.
fn compare(settings: &Arc<Settings>) {
    let mut s = (**settings).clone();
    s.llm_enabled = false;
    let s = Arc::new(s);
    let corridor = Arc::new(Corridor::new());
    let mut sims = build_sims(&s, &corridor);
    let steps = (s.sim_duration_min * 60.0) as usize;
    println!(
        "corridor {:.0} m one way, {} buses, jam {}-{} min, {} °C (synthetic simulation)",
        corridor.length_m,
        s.fleet_size,
        s.jam_start_min,
        s.jam_start_min + s.jam_duration_min,
        s.outside_temp_c
    );
    println!("mode C runs without the LLM here (rule fallback)\n");
    println!(
        "{:<5} {:>4} {:>7} {:>7} {:>7} {:>8} {:>5} {:>8}",
        "clock", "mode", "wait E", "wait W", "mean", "freeze", "bunch", "cv"
    );
    for t in 1..=steps {
        for sim in &mut sims {
            sim.step(1.0);
        }
        if t % 600 == 0 {
            for (mode, sim) in MODES.iter().zip(&sims) {
                let k = sim.kpis();
                println!(
                    "{:<5} {:>4} {:>7.1} {:>7.1} {:>7.1} {:>8} {:>5} {:>8.2}",
                    sim.clock(),
                    mode,
                    k.max_wait_east_min,
                    k.max_wait_west_min,
                    k.mean_wait_min,
                    k.freeze_risk_riders,
                    k.bunched_buses,
                    k.headway_cv
                );
            }
        }
    }
    println!("\nsummary over the run");
    for (mode, sim) in MODES.iter().zip(&sims) {
        let peak = sim.series.iter().map(|p| p.max_wait_min).fold(0.0, f64::max);
        let cv = sim.series.iter().map(|p| p.headway_cv).sum::<f64>() / sim.series.len().max(1) as f64;
        let k = sim.kpis();
        println!(
            "  {mode}: peak wait {peak:.1} min, mean wait {:.1} min, mean headway CV {cv:.2}, delivered {}, \
                  holds {}, standby {}",
            k.mean_wait_min, k.delivered, k.holds, k.standby_dispatched
        );
    }
}
