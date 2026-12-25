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
use serde_json::{Value, json};

use crate::config::{LlmMode, ScenarioKind, Settings};
use crate::controllers::{Controller, DispatchRequest, Headway, LlmAssisted};
use crate::corridor::Corridor;
use crate::knowledge::{build_query, keyword_search};
use crate::llm::{
    Decision, DispatchResult, Dispatcher, POLICY_HOLD_TARGETS, POLICY_MAX_HOLDS, Policy, TERMINALS, prompt_version,
    system_prompt, user_message,
};
use crate::rng::Rng;
use crate::sim::Simulation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Static,
    Rules,
    /// Rules re-tuned from counterfactual diagnosis (see `Headway::tuned`), no LLM.
    TunedRules,
    Llm(LlmMode),
    /// The judge itself as the policy setter: at each moment the LLM would be asked, play every option
    /// out to the end of the run and apply the best. Slow, no LLM; an upper bound for what a policy
    /// setter can gain over mode B, and the source of fine-tuning labels.
    Judge,
    /// Control arm: the most common judge label every time, whatever the telemetry says. A model that
    /// does no better than this has learned the usual answer, not how to read the situation.
    Constant,
}

impl Variant {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "a" | "static" => Some(Variant::Static),
            "b" | "rules" => Some(Variant::Rules),
            "b-tuned" | "rules-tuned" => Some(Variant::TunedRules),
            "judge" | "oracle" => Some(Variant::Judge),
            "constant" => Some(Variant::Constant),
            other => LlmMode::parse(other).map(Variant::Llm),
        }
    }
    pub fn name(self) -> String {
        match self {
            Variant::Static => "A static".into(),
            Variant::Rules => "B rules".into(),
            Variant::TunedRules => "B tuned rules".into(),
            Variant::Judge => "J judge (rollouts)".into(),
            Variant::Constant => "K constant answer".into(),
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
    /// Passenger-minutes spent waiting at stops or on held buses over the whole run (the judge's cost).
    pub lost_passenger_min: f64,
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
    pub prompt_tokens: Vec<u64>,
    pub prompt_ms: Vec<u64>,
    pub output_ms: Vec<u64>,
    pub diagnoses: Vec<Diagnosis>,
    #[serde(skip)]
    pub labels: Vec<Label>,
    pub scenario: String,
    pub wall_s: f64,
}

/// One judge decision: the state the LLM would have seen and every option's cost to the end of the run.
#[derive(Clone, Debug, Serialize)]
pub struct Label {
    pub seed: u64,
    pub clock: String,
    pub scenario: String,
    pub triggers: Vec<String>,
    pub telemetry: Value,
    pub regime: &'static str,
    pub best: Candidate,
    pub best_cost: f64,
    pub default_cost: f64,
    pub worst_cost: f64,
    pub costs: Vec<(Candidate, f64)>,
}

impl Label {
    /// The answer a policy-v3 model should give. Ollama writes keys in the order the schema serializes
    /// them (alphabetical, serde_json's default map), so the training answer uses the same order.
    pub fn answer(&self) -> String {
        json!({"regime": self.regime, "hold": self.best.hold_target_pct, "max": self.best.max_hold_s,
               "standby": self.best.standby, "move": self.best.mv, "mins": (JUDGE_WINDOW_S / 60.0) as i64})
        .to_string()
    }
}

// ------------------------------------------------------------------------------ diagnosis

/// One policy option: hold target, maximum hold and standby release.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Candidate {
    pub hold_target_pct: i64,
    pub max_hold_s: i64,
    pub standby: &'static str,
    #[serde(rename = "move")]
    pub mv: &'static str,
}

/// How an LLM policy decision compares with every alternative, played out from the same state.
#[derive(Clone, Debug, Serialize)]
pub struct Diagnosis {
    pub seed: u64,
    pub clock: String,
    pub triggers: Vec<String>,
    pub regime: String,
    pub chosen: Candidate,
    pub chosen_cost: f64,
    pub default_cost: f64,
    pub best: Candidate,
    pub best_cost: f64,
    pub worst_cost: f64,
    /// Lowest cost of any option, before the tie-break (`best` may cost up to `judge_tie_tol()` more).
    pub min_cost: f64,
    /// chosen − best, in passenger-minutes of waiting over the horizon (0 = optimal).
    pub regret: f64,
    /// chosen − defaults (negative = the LLM beat the default settings).
    pub vs_default: f64,
    #[serde(skip)]
    pub telemetry: Value,
}

/// How long the judge assumes a candidate policy stays in force before mode B's rules take over.
pub const JUDGE_WINDOW_S: f64 = 600.0;
/// Futures each candidate is played out against (common to all candidates, for a fair comparison).
pub const JUDGE_FUTURES_DEFAULT: u64 = 4;
/// Riders waiting longer than this count extra in the judge's cost (a health risk in the cold).
pub const LONG_WAIT_S: f64 = 15.0 * 60.0;

/// Futures per candidate (`JUDGE_FUTURES`, default 4). More futures, less chance of picking noise.
pub fn judge_futures() -> u64 {
    std::env::var("JUDGE_FUTURES").ok().and_then(|v| v.parse().ok()).filter(|&n| n > 0).unwrap_or(JUDGE_FUTURES_DEFAULT)
}

/// Options within this share of the best cost count as ties (`JUDGE_TIE_TOL`, default 0.01; 0 = plain argmin).
pub fn judge_tie_tol() -> f64 {
    std::env::var("JUDGE_TIE_TOL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.01)
}

/// Extra weight per minute for riders waiting longer than [`LONG_WAIT_S`] (`JUDGE_LONG_WAIT_WEIGHT`, default 0).
pub fn long_wait_weight() -> f64 {
    std::env::var("JUDGE_LONG_WAIT_WEIGHT").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

pub fn candidates(standby_available: usize, moves: &[&'static str]) -> Vec<Candidate> {
    let mut standby = vec!["NONE"];
    if standby_available > 0 {
        standby.extend(TERMINALS);
    }
    let mut out = Vec::new();
    for &h in &POLICY_HOLD_TARGETS {
        for &m in &POLICY_MAX_HOLDS {
            for &s in &standby {
                for &mv in moves {
                    out.push(Candidate { hold_target_pct: h, max_hold_s: m, standby: s, mv });
                }
            }
        }
    }
    out
}

/// Passenger-minutes lost from this state to the end of the run if `c` were put in force now:
/// riders waiting at stops plus riders sitting on buses that are being held. (Counting waiting alone
/// rewards holding, because holds even out waits while delaying everyone on board.)
///
/// The candidate runs for [`JUDGE_WINDOW_S`], then mode B's rules (with their standby rule) run to
/// the end. Scoring the whole rest of the run matters: a 15-minute horizon rewarded choices that
/// only moved the cost past the horizon (results/2026-12-15-policy-v2-eval). Everything random that
/// has not happened yet is redrawn from `future_seed`, so the judge cannot exploit knowing the future.
pub fn rollout_full(sim: &Simulation, c: &Candidate, future_seed: u64) -> f64 {
    let mut s = sim.clone();
    s.resample_future(future_seed);
    s.controller = Controller::Fixed { hold_target: c.hold_target_pct as f64 / 100.0, max_hold_s: c.max_hold_s as f64 };
    if c.standby != "NONE" {
        s.dispatch_standby(c.standby, "oracle", "counterfactual");
    }
    if c.mv != "NONE" {
        s.apply_move(c.mv);
    }
    let end = s.settings.sim_duration_min * 60.0;
    let switch_at = s.t + JUDGE_WINDOW_S;
    let mut switched = false;
    let weight = long_wait_weight();
    let mut lost = 0.0;
    while s.t < end - 0.5 {
        if !switched && s.t >= switch_at {
            s.controller = Controller::Headway(Headway::new(true));
            switched = true;
        }
        s.step(1.0);
        lost += (s.waiting_now() + s.riders_on_held_buses()) as f64;
        if weight > 0.0 {
            lost += weight * s.waiting_longer_than(LONG_WAIT_S) as f64;
        }
    }
    lost / 60.0
}

/// Every candidate's mean cost over [`JUDGE_FUTURES`] futures, from one state.
#[derive(Clone, Debug)]
pub struct Judgement {
    pub options: Vec<Candidate>,
    pub costs: Vec<f64>,
    pub best: usize,
}

impl Judgement {
    pub fn cost_of(&self, c: &Candidate) -> Option<f64> {
        self.options.iter().position(|o| o == c).map(|i| self.costs[i])
    }
    pub fn best_cost(&self) -> f64 {
        self.costs[self.best]
    }
}

/// The answer the `constant` control arm always gives (the most common tie-broken judge label).
pub const CONSTANT_CANDIDATE: Candidate =
    Candidate { hold_target_pct: 60, max_hold_s: 60, standby: "NONE", mv: "NONE" };
pub const DEFAULT_CANDIDATE: Candidate =
    Candidate { hold_target_pct: 80, max_hold_s: 180, standby: "NONE", mv: "NONE" };

/// Play every candidate out to the end of the run, in parallel on all CPU cores.
pub fn judge(sim: &Simulation, moves: &[&'static str]) -> Judgement {
    let moves = if moves.is_empty() { &["NONE"][..] } else { moves };
    let options = candidates(sim.standby_available(), moves);
    let futures = judge_futures();
    let base_seed = sim.settings.seed.wrapping_mul(1_000_033) ^ ((sim.t as u64) << 16);
    let jobs: Vec<(usize, u64)> =
        (0..options.len()).flat_map(|i| (0..futures).map(move |f| (i, base_seed.wrapping_add(f)))).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).max(1);
    let results: Vec<(usize, f64)> = std::thread::scope(|scope| {
        let options = &options;
        let handles: Vec<_> = jobs
            .chunks(jobs.len().div_ceil(threads).max(1))
            .map(|chunk| {
                scope.spawn(move || {
                    chunk.iter().map(|&(i, seed)| (i, rollout_full(sim, &options[i], seed))).collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("rollout thread")).collect()
    });
    let mut costs = vec![0.0; options.len()];
    for (i, cost) in results {
        costs[i] += cost / futures as f64;
    }
    let costs: Vec<f64> = costs.into_iter().map(crate::r1).collect();
    let raw = costs.iter().copied().enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |(i, _)| i);
    // Many options score within noise of each other; naming one of them at random gives labels a model
    // cannot learn. Among options within `judge_tie_tol()` of the best, take the simplest: no standby
    // release and no move unless clearly better, then the lightest holding.
    let limit = costs[raw] * (1.0 + judge_tie_tol());
    let best = (0..options.len())
        .filter(|&i| costs[i] <= limit)
        .min_by_key(|&i| {
            let o = &options[i];
            (o.standby != "NONE", o.mv != "NONE", o.hold_target_pct, o.max_hold_s)
        })
        .unwrap_or(raw);
    Judgement { options, costs, best }
}

/// The regime a situation is in, from the simulation (used to label judge decisions).
pub fn regime_of(sim: &Simulation) -> &'static str {
    if sim.jam_active() {
        "jam"
    } else if sim.scenario.since_last_jam_end(sim.t).is_some_and(|s| s < 20.0 * 60.0) {
        "recovery"
    } else {
        "normal"
    }
}

/// Compare an LLM policy with all candidates from the current state.
pub fn diagnose(sim: &Simulation, seed: u64, request: &DispatchRequest, p: &Policy) -> Diagnosis {
    let (triggers, telemetry) = (&request.triggers, &request.telemetry);
    let j = judge(sim, &request.context.moves);
    let standby = ["NONE", TERMINALS[0], TERMINALS[1]].into_iter().find(|t| *t == p.standby).unwrap_or("NONE");
    let chosen = Candidate {
        hold_target_pct: p.hold_target_pct,
        max_hold_s: p.max_hold_s,
        standby: if sim.standby_available() > 0 { standby } else { "NONE" },
        mv: request.context.moves.iter().copied().find(|m| *m == p.mv).unwrap_or("NONE"),
    };
    let options = j.options.clone();
    let costs = j.costs.clone();
    let (best_i, best_cost) = (j.best, j.best_cost());
    let chosen_cost = j.cost_of(&chosen).unwrap_or(f64::NAN);
    let default_cost = j.cost_of(&DEFAULT_CANDIDATE).unwrap_or(f64::NAN);
    Diagnosis {
        seed,
        clock: sim.clock(),
        triggers: triggers.to_vec(),
        regime: p.regime.clone(),
        chosen,
        chosen_cost,
        default_cost,
        best: options[best_i].clone(),
        best_cost,
        worst_cost: costs.iter().copied().fold(f64::MIN, f64::max),
        min_cost: costs.iter().copied().fold(f64::MAX, f64::min),
        regret: crate::r1(chosen_cost - best_cost),
        vs_default: crate::r1(chosen_cost - default_cost),
        telemetry: telemetry.clone(),
    }
}

/// Simulate one full run of `variant` with `seed`, answering LLM requests in lockstep.
pub async fn run_one(
    settings: &Arc<Settings>,
    corridor: &Arc<Corridor>,
    variant: Variant,
    seed: u64,
    dispatcher: Option<&Dispatcher>,
    diagnose_decisions: bool,
) -> RunMetrics {
    let mut s = (**settings).clone();
    s.seed = seed;
    let s = Arc::new(s);
    let controller = match variant {
        Variant::Static => Controller::Static,
        Variant::Rules => Controller::Headway(Headway::new(true)),
        Variant::TunedRules => Controller::Headway(Headway::tuned()),
        Variant::Llm(mode) => {
            Controller::Llm(LlmAssisted::new(true, mode, s.llm_cooldown_s, s.freeze_risk_wait_min, seed))
        }
        // Same triggers, cooldown and telemetry as the compact policy prompt, so labels match its inputs.
        Variant::Judge | Variant::Constant => {
            Controller::Llm(LlmAssisted::new(true, LlmMode::PolicyV3, s.llm_cooldown_s, s.freeze_risk_wait_min, seed))
        }
    };
    let mut sim = Simulation::new(s.clone(), corridor.clone(), controller);
    let steps = (s.sim_duration_min * 60.0) as usize;
    let mut m = RunMetrics { variant: variant.name(), seed, scenario: sim.scenario.summary(), ..Default::default() };
    let (mut cv_sum, mut bunched_sum, mut samples) = (0.0, 0.0, 0usize);
    let mut lost = 0.0;
    let started = Instant::now();

    for t in 1..=steps {
        sim.step(1.0);
        lost += (sim.waiting_now() + sim.riders_on_held_buses()) as f64;
        let request = match &mut sim.controller {
            Controller::Llm(l) => l.take_request(),
            _ => None,
        };
        if let Some(request) = &request
            && matches!(variant, Variant::Judge | Variant::Constant)
        {
            let regime = regime_of(&sim);
            let best = if variant == Variant::Constant {
                CONSTANT_CANDIDATE
            } else {
                let j = judge(&sim, &request.context.moves);
                let best = j.options[j.best].clone();
                m.labels.push(Label {
                    seed,
                    clock: sim.clock(),
                    scenario: sim.scenario.summary(),
                    triggers: request.triggers.clone(),
                    telemetry: request.telemetry.clone(),
                    regime,
                    best: best.clone(),
                    best_cost: j.best_cost(),
                    default_cost: j.cost_of(&DEFAULT_CANDIDATE).unwrap_or(f64::NAN),
                    worst_cost: j.costs.iter().copied().fold(f64::MIN, f64::max),
                    costs: j.options.iter().zip(&j.costs).map(|(o, c)| (o.clone(), *c)).collect(),
                });
                best
            };
            let policy = Policy {
                regime: regime.into(),
                hold_target_pct: best.hold_target_pct,
                max_hold_s: best.max_hold_s,
                standby: best.standby.into(),
                mv: best.mv.into(),
                valid_min: (JUDGE_WINDOW_S / 60.0) as i64,
            };
            let result = DispatchResult {
                decision: Some(Decision {
                    assessment: "rollouts or constant".into(),
                    actions: Vec::new(),
                    policy: Some(policy),
                }),
                latency_ms: 0,
                raw: String::new(),
                error: None,
                output_tokens: None,
                prompt_tokens: None,
                prompt_ms: None,
                output_ms: None,
            };
            let mut controller = std::mem::take(&mut sim.controller);
            if let Controller::Llm(l) = &mut controller {
                l.deliver(&mut sim, request, &result, Vec::new());
                m.interventions += 1;
            }
            sim.controller = controller;
        } else if let (Some(request), Some(d)) = (request, dispatcher) {
            let rules = keyword_search(&build_query(&request.telemetry), 3);
            let result = d.decide(&request, &rules).await;
            m.latency_ms.push(result.latency_ms);
            m.prompt_tokens.extend(result.prompt_tokens);
            m.prompt_ms.extend(result.prompt_ms);
            m.output_ms.extend(result.output_ms);
            if diagnose_decisions && let Some(policy) = result.decision.as_ref().and_then(|d| d.policy.as_ref()) {
                m.diagnoses.push(diagnose(&sim, seed, &request, policy));
            }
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
    // Unrounded: the KPI's one decimal is too coarse for paired comparisons.
    m.mean_wait_min = sim.counters.total_wait_s / sim.counters.boarded.max(1) as f64 / 60.0;
    m.lost_passenger_min = lost / 60.0;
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

const METRICS: [Metric; 6] = [
    ("peak wait (min)", |r| r.peak_wait_min, true),
    ("mean wait (min)", |r| r.mean_wait_min, true),
    ("passenger-min lost", |r| r.lost_passenger_min, true),
    ("mean headway CV", |r| r.mean_headway_cv, true),
    ("mean bunched buses", |r| r.mean_bunched, true),
    ("riders delivered", |r| r.delivered as f64, false),
];

/// Markdown summary: per-variant means, paired differences vs the rule-based mode, LLM stats.
pub fn summarize(runs: &[RunMetrics], variants: &[Variant], seeds: &[u64], settings: &Settings) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.\n\nLockstep evaluation: {} seeds ({}..{}), {} min each, fleet {}, {}, model {}\n",
        seeds.len(),
        seeds.first().unwrap_or(&0),
        seeds.last().unwrap_or(&0),
        settings.sim_duration_min,
        settings.fleet_size,
        match settings.scenario {
            ScenarioKind::Classic => format!(
                "classic scenario (jam {}-{} min)",
                settings.jam_start_min,
                settings.jam_start_min + settings.jam_duration_min
            ),
            ScenarioKind::Varied => "varied scenarios (day, time and incidents drawn per seed)".to_string(),
        },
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
            "\n| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |"
        );
        let _ = writeln!(out, "|---|---|---|---|---|---|---|");
        for v in llm {
            let rs = of(v);
            let n = rs.len().max(1) as f64;
            let total: usize = rs.iter().map(|r| r.actions_total).sum();
            let applied: usize = rs.iter().map(|r| r.actions_applied).sum();
            let lat: Vec<u64> = rs.iter().flat_map(|r| r.latency_ms.clone()).collect();
            let tok: Vec<u64> = rs.iter().flat_map(|r| r.output_tokens.clone()).collect();
            let ptok: Vec<u64> = rs.iter().flat_map(|r| r.prompt_tokens.clone()).collect();
            let pms: Vec<u64> = rs.iter().flat_map(|r| r.prompt_ms.clone()).collect();
            let oms: Vec<u64> = rs.iter().flat_map(|r| r.output_ms.clone()).collect();
            let failed: usize = rs.iter().map(|r| r.llm_failed).sum();
            let accepted = if total > 0 {
                format!("{applied}/{total} ({:.0}%)", 100.0 * applied as f64 / total as f64)
            } else {
                "n/a".into()
            };
            let _ = writeln!(
                out,
                "| {} | {:.1} | {accepted} | {failed} | {:.0} / {:.0} ms | {:.0} · {:.0} ms | {:.0} · {:.0} ms |",
                v.name(),
                rs.iter().map(|r| r.interventions as f64).sum::<f64>() / n,
                percentile(&lat, 0.5),
                percentile(&lat, 0.95),
                percentile(&ptok, 0.5),
                percentile(&pms, 0.5),
                percentile(&tok, 0.5),
                percentile(&oms, 0.5)
            );
        }
    }
    out
}

/// Where the LLM's policy choices lose against the best alternative, and why.
pub fn summarize_diagnoses(ds: &[&Diagnosis]) -> String {
    let mut out = String::new();
    let n = ds.len() as f64;
    let mean = |f: &dyn Fn(&Diagnosis) -> f64| ds.iter().map(|d| f(d)).sum::<f64>() / n;
    let share = |f: &dyn Fn(&Diagnosis) -> bool| 100.0 * ds.iter().filter(|d| f(d)).count() as f64 / n;
    let _ = writeln!(
        out,
        "\n## Decision diagnosis ({} policy decisions, each compared with every alternative, played out to the end of the run against {} redrawn futures)\n",
        ds.len(),
        judge_futures()
    );
    let _ = writeln!(
        out,
        "Cost = passenger-minutes lost from the decision to the end of the run: waiting at stops plus riding on held buses (lower is better). Each option runs {} min, then mode B's rules.\n",
        JUDGE_WINDOW_S / 60.0
    );
    let _ = writeln!(out, "| Measure | Value |\n|---|---|");
    let _ = writeln!(out, "| mean regret vs best alternative | {:.1} passenger-min |", mean(&|d| d.regret));
    let _ = writeln!(
        out,
        "| mean difference vs default settings (80%, 180 s, no standby) | {:+.1} passenger-min |",
        mean(&|d| d.vs_default)
    );
    let _ = writeln!(
        out,
        "| near-optimal (within 2% of best) | {:.0}% |",
        share(&|d| d.regret <= 0.02 * d.best_cost.max(1.0))
    );
    let _ = writeln!(out, "| better than defaults | {:.0}% |", share(&|d| d.vs_default < -0.5));
    let _ = writeln!(out, "| worse than defaults | {:.0}% |", share(&|d| d.vs_default > 0.5));
    let _ = writeln!(
        out,
        "| defaults are near-optimal | {:.0}% |",
        share(&|d| d.default_cost - d.best_cost <= 0.02 * d.best_cost.max(1.0))
    );

    let _ = writeln!(
        out,
        "\nBy regime the LLM chose:\n\n| Regime | decisions | mean regret | mean vs defaults |\n|---|---|---|---|"
    );
    for regime in ["normal", "jam", "recovery"] {
        let rs: Vec<&&Diagnosis> = ds.iter().filter(|d| d.regime == regime).collect();
        if rs.is_empty() {
            continue;
        }
        let k = rs.len() as f64;
        let _ = writeln!(
            out,
            "| {regime} | {} | {:.1} | {:+.1} |",
            rs.len(),
            rs.iter().map(|d| d.regret).sum::<f64>() / k,
            rs.iter().map(|d| d.vs_default).sum::<f64>() / k
        );
    }

    let _ = writeln!(out, "\nHold target: chosen (rows) vs best (columns), counts:\n");
    let _ = writeln!(out, "| chosen \\ best | {} |", POLICY_HOLD_TARGETS.map(|h| format!("{h}%")).join(" | "));
    let _ = writeln!(out, "|---|{}", "---|".repeat(POLICY_HOLD_TARGETS.len()));
    for &c in &POLICY_HOLD_TARGETS {
        let cells: Vec<String> = POLICY_HOLD_TARGETS
            .iter()
            .map(|&b| {
                ds.iter().filter(|d| d.chosen.hold_target_pct == c && d.best.hold_target_pct == b).count().to_string()
            })
            .collect();
        let _ = writeln!(out, "| {c}% | {} |", cells.join(" | "));
    }
    let _ = writeln!(
        out,
        "\nMax hold: chosen mean {:.0} s vs best mean {:.0} s.",
        mean(&|d| d.chosen.max_hold_s as f64),
        mean(&|d| d.best.max_hold_s as f64)
    );
    let released_needlessly = ds.iter().filter(|d| d.chosen.standby != "NONE" && d.best.standby == "NONE").count();
    let missed_release = ds.iter().filter(|d| d.chosen.standby == "NONE" && d.best.standby != "NONE").count();
    let _ = writeln!(
        out,
        "Standby: released when the best was to keep it {released_needlessly} times; kept when the best was to release it {missed_release} times."
    );
    out
}

/// Run every variant for every seed (interleaved), print progress, write results if `out_dir`.
pub async fn run_eval(
    settings: Arc<Settings>,
    seeds: Vec<u64>,
    variants: Vec<Variant>,
    out_dir: Option<&Path>,
    diagnose_decisions: bool,
) -> String {
    let corridor = Arc::new(Corridor::new());
    let dispatcher = Dispatcher::new(settings.clone());
    let mut runs = Vec::new();
    for &seed in &seeds {
        for &v in &variants {
            let d = v.needs_llm().then_some(&dispatcher);
            let r = run_one(&settings, &corridor, v, seed, d, diagnose_decisions).await;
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
    let mut summary = summarize(&runs, &variants, &seeds, &settings);
    let diagnoses: Vec<&Diagnosis> = runs.iter().flat_map(|r| r.diagnoses.iter()).collect();
    if !diagnoses.is_empty() {
        summary.push_str(&summarize_diagnoses(&diagnoses));
    }
    let labels: Vec<&Label> = runs.iter().flat_map(|r| r.labels.iter()).collect();
    if !labels.is_empty() {
        summary.push_str(&summarize_labels(&labels));
    }
    if let Some(dir) = out_dir {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(dir.join("runs.json"), serde_json::to_string_pretty(&runs).unwrap_or_default());
        let _ = std::fs::write(dir.join("summary.md"), &summary);
        if !diagnoses.is_empty() {
            // Oracle-labelled dataset: the state the LLM saw and the best policy found by rollouts.
            let lines: Vec<String> = diagnoses
                .iter()
                .map(|d| {
                    json!({"telemetry": d.telemetry, "best": d.best, "chosen": d.chosen, "regime": d.regime,
                           "best_cost": d.best_cost, "chosen_cost": d.chosen_cost, "default_cost": d.default_cost})
                    .to_string()
                })
                .collect();
            let _ = std::fs::write(dir.join("oracle.jsonl"), lines.join("\n") + "\n");
        }
        let labels: Vec<&Label> = runs.iter().flat_map(|r| r.labels.iter()).collect();
        if !labels.is_empty() {
            let lines: Vec<String> = labels.iter().map(|l| serde_json::to_string(l).unwrap_or_default()).collect();
            let _ = std::fs::write(dir.join("labels.jsonl"), lines.join("\n") + "\n");
            // Chat-format fine-tuning data: exactly the messages a policy-v3 model sees, and the judge's answer.
            let system = system_prompt(&settings, LlmMode::PolicyV3);
            let chats: Vec<String> = labels
                .iter()
                .map(|l| {
                    let rules = keyword_search(&build_query(&l.telemetry), 3);
                    json!({"messages": [
                        {"role": "system", "content": system},
                        {"role": "user", "content": user_message(&l.telemetry, &rules)},
                        {"role": "assistant", "content": l.answer()},
                    ], "seed": l.seed, "clock": l.clock, "gain_vs_default": crate::r1(l.default_cost - l.best_cost)})
                    .to_string()
                })
                .collect();
            let _ = std::fs::write(dir.join("train.jsonl"), chats.join("\n") + "\n");
        }
    }
    summary
}

/// What the judge chose, and how much it gained over the default settings at each decision.
pub fn summarize_labels(ls: &[&Label]) -> String {
    let mut out = String::new();
    let n = ls.len().max(1) as f64;
    let gain: Vec<f64> = ls.iter().map(|l| l.default_cost - l.best_cost).collect();
    let _ = writeln!(
        out,
        "\n## Judge decisions ({} decisions; every option played to the end of the run against {} redrawn futures)\n",
        ls.len(),
        judge_futures()
    );
    let _ = writeln!(out, "| Measure | Value |\n|---|---|");
    let _ =
        writeln!(out, "| mean gain of best option over defaults | {:.1} passenger-min |", gain.iter().sum::<f64>() / n);
    let _ = writeln!(
        out,
        "| defaults within 1% of best | {:.0}% |",
        100.0 * ls.iter().filter(|l| l.default_cost - l.best_cost <= 0.01 * l.best_cost.max(1.0)).count() as f64 / n
    );
    let _ = writeln!(
        out,
        "| mean spread best to worst option | {:.1} passenger-min |",
        ls.iter().map(|l| l.worst_cost - l.best_cost).sum::<f64>() / n
    );
    let with_standby: Vec<&&Label> = ls.iter().filter(|l| l.costs.iter().any(|(c, _)| c.standby != "NONE")).collect();
    let _ = writeln!(
        out,
        "| best released a standby bus | {} of {} decisions where one was available |",
        with_standby.iter().filter(|l| l.best.standby != "NONE").count(),
        with_standby.len()
    );
    for mv in ["SHORT_TURN", "EXPRESS"] {
        let offered = ls.iter().filter(|l| l.costs.iter().any(|(c, _)| c.mv == mv)).count();
        let chosen = ls.iter().filter(|l| l.best.mv == mv).count();
        let _ = writeln!(out, "| best used {mv} | {chosen} of {offered} decisions where it was possible |");
    }
    let _ = writeln!(out, "\nBest settings, counts (hold target rows, max hold columns):\n");
    let _ = writeln!(out, "| hold \\ max | {} |", POLICY_MAX_HOLDS.map(|m| format!("{m} s")).join(" | "));
    let _ = writeln!(out, "|---|{}", "---|".repeat(POLICY_MAX_HOLDS.len()));
    for &h in &POLICY_HOLD_TARGETS {
        let cells: Vec<String> = POLICY_MAX_HOLDS
            .iter()
            .map(|&m| ls.iter().filter(|l| l.best.hold_target_pct == h && l.best.max_hold_s == m).count().to_string())
            .collect();
        let _ = writeln!(out, "| {h}% | {} |", cells.join(" | "));
    }
    let _ = writeln!(
        out,
        "\nBy regime:\n\n| Regime | decisions | mean gain over defaults | best kept defaults |\n|---|---|---|---|"
    );
    for regime in ["normal", "jam", "recovery"] {
        let rs: Vec<&&Label> = ls.iter().filter(|l| l.regime == regime).collect();
        if rs.is_empty() {
            continue;
        }
        let k = rs.len() as f64;
        let _ = writeln!(
            out,
            "| {regime} | {} | {:.1} | {:.0}% |",
            rs.len(),
            rs.iter().map(|l| l.default_cost - l.best_cost).sum::<f64>() / k,
            100.0 * rs.iter().filter(|l| l.best == DEFAULT_CANDIDATE).count() as f64 / k
        );
    }
    out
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
