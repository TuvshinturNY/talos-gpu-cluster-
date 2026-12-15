//! Lockstep, multi-seed evaluation of the dispatch modes.
//!
//! Each run simulates a full morning headless. When mode C asks the LLM, the simulation pauses
//! until the answer arrives (lockstep), so results measure decision quality, not GPU speed.
//! Every variant sees the same seeds; results are reported as paired differences against the
//! rule-based mode with bootstrap 95% confidence intervals.
//!
//! Retrieval uses the in-memory keyword search (no database), so runs need only Ollama.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;

use crate::config::{LlmMode, Settings};
use crate::controllers::{Controller, Headway, LlmAssisted};
use crate::corridor::Corridor;
use crate::knowledge::{build_query, keyword_search};
use crate::llm::{Dispatcher, prompt_version};
use crate::rng::Rng;
use crate::sim::Simulation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Static,
    Rules,
    Llm(LlmMode),
}

impl Variant {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "a" | "static" => Some(Variant::Static),
            "b" | "rules" => Some(Variant::Rules),
            other => LlmMode::parse(other).map(Variant::Llm),
        }
    }
    pub fn name(self) -> String {
        match self {
            Variant::Static => "A static".into(),
            Variant::Rules => "B rules".into(),
            Variant::Llm(m) => format!("C {}", prompt_version(m)),
        }
    }
    fn needs_llm(self) -> bool {
        matches!(self, Variant::Llm(m) if m != LlmMode::Placebo)
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct RunMetrics {
    pub variant: String,
    pub seed: u64,
    pub peak_wait_min: f64,
    pub mean_wait_min: f64,
    pub mean_headway_cv: f64,
    pub mean_bunched: f64,
    pub peak_waiting_over_20: usize,
    pub delivered: u64,
    pub holds: u64,
    pub standby_used: u64,
    pub interventions: usize,
    pub llm_failed: usize,
    pub actions_total: usize,
    pub actions_applied: usize,
    pub latency_ms: Vec<u64>,
    pub output_tokens: Vec<u64>,
    pub wall_s: f64,
}

/// Simulate one full run of `variant` with `seed`, answering LLM requests in lockstep.
pub async fn run_one(
    settings: &Arc<Settings>,
    corridor: &Arc<Corridor>,
    variant: Variant,
    seed: u64,
    dispatcher: Option<&Dispatcher>,
) -> RunMetrics {
    let mut s = (**settings).clone();
    s.seed = seed;
    let s = Arc::new(s);
    let controller = match variant {
        Variant::Static => Controller::Static,
        Variant::Rules => Controller::Headway(Headway::new(true)),
        Variant::Llm(mode) => {
            Controller::Llm(LlmAssisted::new(true, mode, s.llm_cooldown_s, s.freeze_risk_wait_min, seed))
        }
    };
    let mut sim = Simulation::new(s.clone(), corridor.clone(), controller);
    let steps = (s.sim_duration_min * 60.0) as usize;
    let mut m = RunMetrics { variant: variant.name(), seed, ..Default::default() };
    let (mut cv_sum, mut bunched_sum, mut samples) = (0.0, 0.0, 0usize);
    let started = Instant::now();

    for t in 1..=steps {
        sim.step(1.0);
        let request = match &mut sim.controller {
            Controller::Llm(l) => l.take_request(),
            _ => None,
        };
        if let (Some(request), Some(d)) = (request, dispatcher) {
            let rules = keyword_search(&build_query(&request.telemetry), 3);
            let result = d.decide(&request, &rules).await;
            m.latency_ms.push(result.latency_ms);
            if let Some(tokens) = result.output_tokens {
                m.output_tokens.push(tokens);
            }
            if let Some(e) = &result.error {
                if m.llm_failed == 0 {
                    eprintln!("seed {seed} {}: first LLM failure: {e}", variant.name());
                }
                m.llm_failed += 1;
            }
            let mut controller = std::mem::take(&mut sim.controller);
            if let Controller::Llm(l) = &mut controller {
                let entry = l.deliver(&mut sim, &request, &result, rules.iter().map(|r| r.title.clone()).collect());
                m.interventions += 1;
                m.actions_total += entry.actions.len();
                m.actions_applied += entry.actions.iter().filter(|a| a.applied).count();
            }
            sim.controller = controller;
        }
        if t % 60 == 0 {
            let k = sim.kpis();
            cv_sum += k.headway_cv;
            bunched_sum += k.bunched_buses as f64;
            m.peak_waiting_over_20 = m.peak_waiting_over_20.max(k.freeze_risk_riders);
            samples += 1;
        }
    }
    if let Controller::Llm(l) = &sim.controller
        && l.mode == LlmMode::Placebo
    {
        m.interventions = l.decisions.len();
    }
    let k = sim.kpis();
    m.peak_wait_min = sim.series.iter().map(|p| p.max_wait_min).fold(0.0, f64::max);
    m.mean_wait_min = k.mean_wait_min;
    m.mean_headway_cv = crate::r2(cv_sum / samples.max(1) as f64);
    m.mean_bunched = crate::r2(bunched_sum / samples.max(1) as f64);
    m.delivered = k.delivered;
    m.holds = k.holds;
    m.standby_used = k.standby_dispatched;
    m.wall_s = crate::r1(started.elapsed().as_secs_f64());
    m
}

/// Mean and bootstrap 95% CI of paired differences.
pub fn paired_ci(diffs: &[f64], seed: u64) -> (f64, f64, f64) {
    if diffs.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let n = diffs.len();
    let mean = diffs.iter().sum::<f64>() / n as f64;
    let mut rng = Rng::new(seed);
    let mut means: Vec<f64> = (0..4000)
        .map(|_| (0..n).map(|_| diffs[((rng.f64() * n as f64) as usize).min(n - 1)]).sum::<f64>() / n as f64)
        .collect();
    means.sort_by(|a, b| a.total_cmp(b));
    (mean, means[(0.025 * means.len() as f64) as usize], means[(0.975 * means.len() as f64) as usize - 1])
}

fn percentile(values: &[u64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_unstable();
    v[((p * (v.len() - 1) as f64).round() as usize).min(v.len() - 1)] as f64
}

type Metric = (&'static str, fn(&RunMetrics) -> f64, bool); // (name, getter, lower is better)

const METRICS: [Metric; 5] = [
    ("peak wait (min)", |r| r.peak_wait_min, true),
    ("mean wait (min)", |r| r.mean_wait_min, true),
    ("mean headway CV", |r| r.mean_headway_cv, true),
    ("mean bunched buses", |r| r.mean_bunched, true),
    ("riders delivered", |r| r.delivered as f64, false),
];

/// Markdown summary: per-variant means, paired differences vs the rule-based mode, LLM stats.
pub fn summarize(runs: &[RunMetrics], variants: &[Variant], seeds: &[u64], settings: &Settings) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Lockstep evaluation: {} seeds ({}..{}), {} min each, fleet {}, jam {}-{} min, model {}\n",
        seeds.len(),
        seeds.first().unwrap_or(&0),
        seeds.last().unwrap_or(&0),
        settings.sim_duration_min,
        settings.fleet_size,
        settings.jam_start_min,
        settings.jam_start_min + settings.jam_duration_min,
        settings.llm_model
    );
    let of = |v: &Variant| runs.iter().filter(|r| r.variant == v.name()).collect::<Vec<_>>();
    let _ = writeln!(out, "| Variant | {} | holds | standby |", METRICS.map(|m| m.0).join(" | "));
    let _ = writeln!(out, "|---|{}---|---|", "---|".repeat(METRICS.len()));
    for v in variants {
        let rs = of(v);
        let n = rs.len().max(1) as f64;
        let cells: Vec<String> =
            METRICS.iter().map(|(_, f, _)| format!("{:.2}", rs.iter().map(|r| f(r)).sum::<f64>() / n)).collect();
        let holds = rs.iter().map(|r| r.holds as f64).sum::<f64>() / n;
        let standby = rs.iter().map(|r| r.standby_used as f64).sum::<f64>() / n;
        let _ = writeln!(out, "| {} | {} | {holds:.0} | {standby:.1} |", v.name(), cells.join(" | "));
    }

    let reference = Variant::Rules;
    if variants.contains(&reference) {
        let _ = writeln!(
            out,
            "\nPaired difference vs {} (mean [95% bootstrap CI]; * = CI excludes 0):\n",
            reference.name()
        );
        let _ = writeln!(out, "| Variant | {} |", METRICS.map(|m| m.0).join(" | "));
        let _ = writeln!(out, "|---|{}", "---|".repeat(METRICS.len()));
        let base = of(&reference);
        for v in variants.iter().filter(|v| **v != reference) {
            let rs = of(v);
            let cells: Vec<String> = METRICS
                .iter()
                .enumerate()
                .map(|(i, (_, f, lower_better))| {
                    let diffs: Vec<f64> =
                        rs.iter().filter_map(|r| base.iter().find(|b| b.seed == r.seed).map(|b| f(r) - f(b))).collect();
                    let (mean, lo, hi) = paired_ci(&diffs, 7 + i as u64);
                    let significant = lo > 0.0 || hi < 0.0;
                    let better = if *lower_better { mean < 0.0 } else { mean > 0.0 };
                    let mark = if significant { if better { " * better" } else { " * worse" } } else { "" };
                    format!("{mean:+.2} [{lo:+.2}, {hi:+.2}]{mark}")
                })
                .collect();
            let _ = writeln!(out, "| {} | {} |", v.name(), cells.join(" | "));
        }
    }

    let llm: Vec<&Variant> = variants.iter().filter(|v| matches!(v, Variant::Llm(_))).collect();
    if !llm.is_empty() {
        let _ = writeln!(
            out,
            "\n| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | output tokens p50 |"
        );
        let _ = writeln!(out, "|---|---|---|---|---|---|");
        for v in llm {
            let rs = of(v);
            let n = rs.len().max(1) as f64;
            let total: usize = rs.iter().map(|r| r.actions_total).sum();
            let applied: usize = rs.iter().map(|r| r.actions_applied).sum();
            let lat: Vec<u64> = rs.iter().flat_map(|r| r.latency_ms.clone()).collect();
            let tok: Vec<u64> = rs.iter().flat_map(|r| r.output_tokens.clone()).collect();
            let failed: usize = rs.iter().map(|r| r.llm_failed).sum();
            let accepted = if total > 0 {
                format!("{applied}/{total} ({:.0}%)", 100.0 * applied as f64 / total as f64)
            } else {
                "n/a".into()
            };
            let _ = writeln!(
                out,
                "| {} | {:.1} | {accepted} | {failed} | {:.0} / {:.0} ms | {:.0} |",
                v.name(),
                rs.iter().map(|r| r.interventions as f64).sum::<f64>() / n,
                percentile(&lat, 0.5),
                percentile(&lat, 0.95),
                percentile(&tok, 0.5)
            );
        }
    }
    out
}

/// Run every variant for every seed (interleaved), print progress, write results if `out_dir`.
pub async fn run_eval(
    settings: Arc<Settings>,
    seeds: Vec<u64>,
    variants: Vec<Variant>,
    out_dir: Option<&Path>,
) -> String {
    let corridor = Arc::new(Corridor::new());
    let dispatcher = Dispatcher::new(settings.clone());
    let mut runs = Vec::new();
    for &seed in &seeds {
        for &v in &variants {
            let d = v.needs_llm().then_some(&dispatcher);
            let r = run_one(&settings, &corridor, v, seed, d).await;
            println!(
                "seed {seed:>3} {:<16} peak {:>5.1} mean {:>4.1} cv {:.2} delivered {:>5} holds {:>4} calls {:>3} ok {}/{} ({:.0}s)",
                r.variant,
                r.peak_wait_min,
                r.mean_wait_min,
                r.mean_headway_cv,
                r.delivered,
                r.holds,
                r.interventions,
                r.actions_applied,
                r.actions_total,
                r.wall_s
            );
            runs.push(r);
        }
    }
    if variants.iter().any(|v| v.needs_llm()) {
        dispatcher.unload().await; // free the runner's prompt cache (see Dispatcher::unload)
    }
    let summary = summarize(&runs, &variants, &seeds, &settings);
    if let Some(dir) = out_dir {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(dir.join("runs.json"), serde_json::to_string_pretty(&runs).unwrap_or_default());
        let _ = std::fs::write(dir.join("summary.md"), &summary);
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_ci_brackets_the_mean() {
        let diffs = [1.0, 2.0, 3.0, 2.5, 1.5];
        let (mean, lo, hi) = paired_ci(&diffs, 1);
        assert!((mean - 2.0).abs() < 1e-9 && lo <= mean && mean <= hi && lo > 0.0);
    }

    #[test]
    fn variant_names_parse() {
        assert_eq!(Variant::parse("b"), Some(Variant::Rules));
        assert_eq!(Variant::parse("policy"), Some(Variant::Llm(LlmMode::Policy)));
        assert_eq!(Variant::parse("nonsense"), None);
    }
}
