//! Dispatch strategies, one per simulation mode.
//!
//! * A `Static`: fixed spacing at the start, then no control. The baseline that bunches.
//! * B `Headway`: deterministic rules. Hold a bus at its stop until the bus ahead is far
//!   enough away, and put a standby bus into a very large gap.
//! * C `Llm`: B's holding rule plus an LLM consulted only on anomalies. How the LLM acts depends
//!   on [`LlmMode`]: per-bus actions (v1 or v2 schema), or `policy`, where it only sets the rule's
//!   parameters for a validity window and may release a standby bus. `placebo` makes random
//!   parameter changes at the same moments, as an evaluation control. Every LLM output passes a
//!   validator before it touches the simulation; if the LLM is slow or unreachable, B's rules run.

use std::collections::{HashSet, VecDeque};

use serde::Serialize;
use serde_json::{Value, json};

use crate::config::LlmMode;
use crate::llm::{
    Action, ActionName, DispatchResult, POLICY_HOLD_TARGETS, POLICY_MAX_HOLDS, POLICY_REGIMES, POLICY_VALID_MIN,
    Policy, RequestContext, TERMINALS, prompt_version,
};
use crate::r1;
use crate::rng::Rng;
use crate::sim::{BusState, CAPACITY, Simulation};

pub const MAX_RULE_HOLD_S: f64 = 180.0;
pub const HOLD_TARGET_FRACTION: f64 = 0.8; // default: hold until the gap ahead is 80% of the target headway
pub const MAX_LLM_HOLD_S: f64 = 180.0;
pub const MIN_LLM_HOLD_S: f64 = 30.0;
pub const STANDBY_GAP_FACTOR: f64 = 2.2; // a gap this many target headways wide gets a standby bus
pub const STANDBY_COOLDOWN_S: f64 = 600.0;
pub const SHORT_TURN_COOLDOWN_S: f64 = 600.0;
pub const MAX_ACTIONS_PER_DECISION: usize = 3;

// Only three controllers exist per run, so the size gap between variants costs nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Default, Clone)]
pub enum Controller {
    #[default]
    Static,
    Headway(Headway),
    Llm(LlmAssisted),
    /// Holding rule with fixed parameters and nothing else. Used to play out candidate policies
    /// in counterfactual diagnosis (see `eval`).
    Fixed {
        hold_target: f64,
        max_hold_s: f64,
    },
}

impl Controller {
    pub fn key(&self) -> &'static str {
        match self {
            Controller::Static => "A",
            Controller::Headway(_) => "B",
            Controller::Llm(_) => "C",
            Controller::Fixed { .. } => "F",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Controller::Static => "A · Static schedule",
            Controller::Headway(_) => "B · Rule-based headway control",
            Controller::Llm(_) => "C · LLM-assisted dispatch",
            Controller::Fixed { .. } => "F · Fixed holding parameters",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Controller::Static => "Buses start evenly spaced, then run with fixed layovers and no headway control.",
            Controller::Headway(_) => {
                "Holds each bus at its stop until the bus ahead is at least 80% of the target headway away \
                 (up to 3 min), and dispatches a standby bus into a gap wider than 2.2 target headways."
            }
            Controller::Llm(_) => {
                "Mode B's holding rule plus an LLM supervisor (Ollama) that is called on anomalies. \
                 Falls back to mode B's rules."
            }
            Controller::Fixed { .. } => "Holding rule with fixed parameters; used for counterfactual diagnosis.",
        }
    }

    pub fn reset(&mut self) {
        match self {
            Controller::Static | Controller::Fixed { .. } => {}
            Controller::Headway(h) => h.reset(),
            Controller::Llm(l) => l.reset(),
        }
    }

    /// Seconds to hold bus `i` before it leaves its current stop.
    pub fn hold_seconds(&self, sim: &Simulation, i: usize) -> f64 {
        match self {
            Controller::Static => 0.0,
            Controller::Headway(h) => forward_headway_hold(sim, i, h.hold_target, h.max_hold_s),
            Controller::Llm(l) => {
                let (target, cap) = l.hold_params(sim.t);
                forward_headway_hold(sim, i, target, cap)
            }
            Controller::Fixed { hold_target, max_hold_s } => forward_headway_hold(sim, i, *hold_target, *max_hold_s),
        }
    }

    /// Called once per simulated minute.
    pub fn periodic(&mut self, sim: &mut Simulation) {
        match self {
            Controller::Static | Controller::Fixed { .. } => {}
            Controller::Headway(h) => h.periodic(sim),
            Controller::Llm(l) => l.periodic(sim),
        }
    }
}

/// Forward-headway holding: wait until the bus ahead is `target` × target headway away, at most
/// `cap` seconds. Applied to every bus of a bunch in turn, this spreads the bunch from the front.
fn forward_headway_hold(sim: &Simulation, i: usize, target: f64, cap: f64) -> f64 {
    let Some((ahead_m, _)) = sim.gaps_m()[i] else { return 0.0 };
    let ahead = sim.m_to_min(ahead_m) * 60.0;
    let wanted = target * sim.target_headway_s();
    if ahead < wanted { (wanted - ahead).min(cap) } else { 0.0 }
}

// --------------------------------------------------------------------------- mode B
#[derive(Clone)]
pub struct Headway {
    pub standby_rule: bool,
    pub hold_target: f64,
    pub max_hold_s: f64,
    pub standby_gap_factor: f64,
    next_standby_t: f64,
}

impl Headway {
    /// Mode B as designed: 80% hold target, holds up to 180 s, standby into gaps over 2.2 headways.
    pub fn new(standby_rule: bool) -> Self {
        Headway {
            standby_rule,
            hold_target: HOLD_TARGET_FRACTION,
            max_hold_s: MAX_RULE_HOLD_S,
            standby_gap_factor: STANDBY_GAP_FACTOR,
            next_standby_t: 0.0,
        }
    }

    /// Rules re-tuned from counterfactual diagnosis: light holding (60%, at most 60 s) and standby
    /// buses released into any gap over 1.2 target headways. No LLM involved.
    pub fn tuned() -> Self {
        Headway { hold_target: 0.6, max_hold_s: 60.0, standby_gap_factor: 1.2, ..Headway::new(true) }
    }

    fn reset(&mut self) {
        self.next_standby_t = 0.0;
    }

    fn periodic(&mut self, sim: &mut Simulation) {
        if self.standby_rule {
            self.standby_into_largest_gap(sim, "rule", "rule: gap wider than 2.2 target headways");
        }
    }

    pub fn standby_into_largest_gap(&mut self, sim: &mut Simulation, source: &'static str, reason: &str) -> bool {
        if sim.standby_available() == 0 || sim.t < self.next_standby_t {
            return false;
        }
        let loop_m = sim.corridor.loop_m;
        let order = sim.in_service_order();
        if order.len() < 2 {
            return false;
        }
        // Largest forward gap, from a follower to the bus ahead of it.
        let (follower, gap) = order
            .iter()
            .enumerate()
            .map(|(k, &i)| (i, (sim.buses[order[(k + 1) % order.len()]].pos - sim.buses[i].pos).rem_euclid(loop_m)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("at least two buses");
        if sim.m_to_min(gap) * 60.0 < self.standby_gap_factor * sim.target_headway_s() {
            return false;
        }
        let follower_pos = sim.buses[follower].pos;
        // Prefer the terminal nearest the middle of the gap.
        let best = sim
            .corridor
            .terminals()
            .filter_map(|p| {
                let into_gap = (p.pos - follower_pos).rem_euclid(loop_m);
                (into_gap > 0.0 && into_gap < gap).then(|| (p.stop().key, (into_gap - gap / 2.0).abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(key, _)| key);
        if let Some(key) = best
            && sim.dispatch_standby(key, source, reason)
        {
            self.next_standby_t = sim.t + STANDBY_COOLDOWN_S;
            return true;
        }
        false
    }
}

// --------------------------------------------------------------------------- mode C
#[derive(Clone)]
pub struct DispatchRequest {
    pub telemetry: Value,
    pub requested_at_s: f64,
    pub triggers: Vec<String>,
    pub context: RequestContext,
}

#[derive(Clone, Debug, Serialize)]
pub struct ActionOutcome {
    pub action: ActionName,
    pub bus_id: Option<String>,
    pub terminal: Option<String>,
    pub seconds: Option<i64>,
    pub stops: Option<i64>,
    pub reason: String,
    pub applied: bool,
    /// Stable machine-readable result, for translated UIs (e.g. "hold_set", "no_standby").
    pub code: &'static str,
    /// English explanation of the result.
    pub note: String,
    /// Stop key, for actions tied to a stop (short-turns).
    pub stop: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DecisionEntry {
    pub requested_at: String,
    pub applied_at: String,
    pub staleness_min: f64,
    pub triggers: Vec<String>,
    pub latency_ms: u64,
    pub output_tokens: Option<u64>,
    pub rules: Vec<String>,
    pub assessment: String,
    pub actions: Vec<ActionOutcome>,
    /// Policy mode: the settings that were put in force.
    pub policy: Option<Policy>,
    pub mode: &'static str,
    pub prompt_version: &'static str,
    pub error: Option<String>,
}

/// Rule parameters currently set by the LLM (or the placebo), until `until_t`.
#[derive(Clone, Debug)]
pub struct ActivePolicy {
    pub regime: String,
    pub hold_target: f64,
    pub max_hold_s: f64,
    pub until_t: f64,
}

#[derive(Clone)]
pub struct LlmAssisted {
    pub llm_enabled: bool,
    pub mode: LlmMode,
    pub cooldown_s: f64,
    pub freeze_risk_wait_min: f64,
    pub base: Headway,
    pub pending: Option<DispatchRequest>,
    pub in_flight: bool,
    pub last_request_t: f64,
    pub llm_ok: Option<bool>, // None until the first answer
    pub decisions: VecDeque<DecisionEntry>,
    pub policy: Option<ActivePolicy>,
    trigger_streak: u32,
    next_short_turn_t: f64,
    seed: u64,
    rng: Rng,
}

impl LlmAssisted {
    pub fn new(llm_enabled: bool, mode: LlmMode, cooldown_s: f64, freeze_risk_wait_min: f64, seed: u64) -> Self {
        LlmAssisted {
            llm_enabled,
            mode,
            cooldown_s,
            freeze_risk_wait_min,
            base: Headway::new(false),
            pending: None,
            in_flight: false,
            last_request_t: f64::NEG_INFINITY,
            llm_ok: None,
            decisions: VecDeque::new(),
            policy: None,
            trigger_streak: 0,
            next_short_turn_t: 0.0,
            seed,
            rng: Rng::new(seed ^ 0x9E37_79B9),
        }
    }

    fn reset(&mut self) {
        *self = LlmAssisted::new(self.llm_enabled, self.mode, self.cooldown_s, self.freeze_risk_wait_min, self.seed);
    }

    /// (hold target as a fraction of the target headway, maximum hold in seconds) right now.
    pub fn hold_params(&self, t: f64) -> (f64, f64) {
        match &self.policy {
            Some(p) if t < p.until_t => (p.hold_target, p.max_hold_s),
            _ => (HOLD_TARGET_FRACTION, MAX_RULE_HOLD_S),
        }
    }

    fn periodic(&mut self, sim: &mut Simulation) {
        if self.policy.as_ref().is_some_and(|p| sim.t >= p.until_t) {
            self.policy = None; // validity window over: back to the defaults
        }
        let placebo = self.mode == LlmMode::Placebo;
        if !placebo && (!self.llm_enabled || self.llm_ok == Some(false)) {
            self.base.standby_into_largest_gap(sim, "fallback", "fallback rule: LLM unavailable");
        }

        let triggers = self.triggers(sim);
        self.trigger_streak = if triggers.is_empty() { 0 } else { self.trigger_streak + 1 };
        // v2 modes need the anomaly on two consecutive checks (hysteresis); v1 kept its original behaviour.
        let needed = if self.mode == LlmMode::ActionsV1 { 1 } else { 2 };
        if self.in_flight || sim.t - self.last_request_t < self.cooldown_s || self.trigger_streak < needed {
            return;
        }
        if placebo {
            self.last_request_t = sim.t;
            self.apply_placebo(sim, triggers);
            return;
        }
        if !self.llm_enabled {
            return;
        }
        let context = RequestContext {
            mode: self.mode,
            bus_ids: sim
                .in_service_order()
                .into_iter()
                .filter(|&i| !sim.buses[i].short_turn)
                .map(|i| sim.buses[i].id.clone())
                .collect(),
            standby_available: sim.standby_available(),
            moves: sim.feasible_moves(sim.t >= self.next_short_turn_t),
        };
        let telemetry = match self.mode {
            LlmMode::ActionsV1 | LlmMode::Placebo => sim.telemetry(&triggers),
            LlmMode::Actions => sim.telemetry_v2(&triggers, true, self.state_extra(sim)),
            LlmMode::Policy | LlmMode::PolicyV2 | LlmMode::PolicyV3 => {
                sim.telemetry_v2(&triggers, false, self.state_extra(sim))
            }
        };
        self.pending = Some(DispatchRequest { telemetry, requested_at_s: sim.t, triggers, context });
        self.in_flight = true;
        self.last_request_t = sim.t;
    }

    /// Budgets and current settings, shown to the LLM so it can plan scarce resources.
    fn state_extra(&self, sim: &Simulation) -> Value {
        let (target, cap) = self.hold_params(sim.t);
        let mut extra = json!({
            "budgets": {
                "standby_buses_left": sim.standby_available(),
                "short_turn_available": sim.t >= self.next_short_turn_t,
            },
        });
        if matches!(self.mode, LlmMode::Policy | LlmMode::PolicyV2 | LlmMode::PolicyV3) {
            extra["policy_now"] = json!({
                "regime": self.policy.as_ref().map_or("normal (default)", |p| p.regime.as_str()),
                "hold_target_pct": (target * 100.0).round(),
                "max_hold_s": cap,
                "minutes_left": self.policy.as_ref().map_or(0.0, |p| r1((p.until_t - sim.t).max(0.0) / 60.0)),
            });
        }
        extra
    }

    pub fn triggers(&self, sim: &Simulation) -> Vec<String> {
        let k = sim.kpis();
        let mut found = Vec::new();
        if sim.jam_active() {
            found.push("traffic jam active".to_string());
        }
        if sim.scenario.surges.iter().any(|s| s.active(sim.t)) {
            found.push("crowd at a stop".to_string());
        }
        // From the knowledge base only, not from today's draw: a usual jam window opens soon.
        if let Some(m) = sim.scenario.next_expected_jam_in(sim.t, 15) {
            found.push(format!("usual jam window opens in {m} min"));
        }
        if k.bunched_buses >= 3 {
            found.push(format!("{} buses bunched", k.bunched_buses));
        }
        if k.headway_cv >= 0.45 {
            found.push(format!("headway CV {}", k.headway_cv));
        }
        if k.max_wait_min >= 0.75 * self.freeze_risk_wait_min {
            found.push(format!("longest wait {} min", k.max_wait_min));
        }
        found
    }

    pub fn take_request(&mut self) -> Option<DispatchRequest> {
        self.pending.take()
    }

    /// Apply an LLM answer. Called between simulation steps (or immediately, in lockstep evaluation).
    pub fn deliver(
        &mut self,
        sim: &mut Simulation,
        request: &DispatchRequest,
        result: &DispatchResult,
        rules: Vec<String>,
    ) -> DecisionEntry {
        self.in_flight = false;
        let mut entry = DecisionEntry {
            requested_at: request.telemetry["sim_clock"].as_str().unwrap_or_default().to_string(),
            applied_at: sim.clock(),
            staleness_min: r1((sim.t - request.requested_at_s) / 60.0),
            triggers: request.triggers.clone(),
            latency_ms: result.latency_ms,
            output_tokens: result.output_tokens,
            rules,
            assessment: String::new(),
            actions: Vec::new(),
            policy: None,
            mode: request.context.mode.as_str(),
            prompt_version: prompt_version(request.context.mode),
            error: result.error.clone(),
        };
        match (&result.decision, &result.error) {
            (Some(decision), None) => {
                self.llm_ok = Some(true);
                entry.assessment = decision.assessment.clone();
                if let Some(policy) = &decision.policy {
                    entry.actions = self.apply_policy(sim, policy);
                    entry.policy = Some(policy.clone());
                } else {
                    let mut seen = HashSet::new();
                    for (n, action) in decision.actions.iter().enumerate() {
                        let outcome = if n >= MAX_ACTIONS_PER_DECISION {
                            outcome(action, false, "too_many", "more than 3 actions")
                        } else if action.bus_id.as_ref().is_some_and(|id| !seen.insert(id.clone())) {
                            outcome(action, false, "duplicate_bus", "the same bus twice in one decision")
                        } else {
                            self.apply(sim, action)
                        };
                        entry.actions.push(outcome);
                    }
                }
            }
            _ => {
                self.llm_ok = Some(false);
                entry.assessment = "LLM unavailable: mode B rules stay in charge.".into();
            }
        }
        self.record(entry.clone());
        entry
    }

    fn record(&mut self, entry: DecisionEntry) {
        self.decisions.push_front(entry);
        self.decisions.truncate(25);
    }

    /// Put validated policy settings in force; release a standby bus if asked.
    fn apply_policy(&mut self, sim: &mut Simulation, p: &Policy) -> Vec<ActionOutcome> {
        let regime = if POLICY_REGIMES.contains(&p.regime.as_str()) { p.regime.clone() } else { "normal".into() };
        let target = (p.hold_target_pct as f64 / 100.0).clamp(0.5, 0.95);
        let cap = (p.max_hold_s as f64).clamp(30.0, MAX_RULE_HOLD_S);
        let valid = (p.valid_min as f64).clamp(3.0, 20.0);
        self.policy =
            Some(ActivePolicy { regime, hold_target: target, max_hold_s: cap, until_t: sim.t + valid * 60.0 });
        let mut out = Vec::new();
        if p.standby != "NONE" {
            let mut release = Action::new(ActionName::DispatchStandby);
            release.terminal = Some(p.standby.clone());
            out.push(self.apply(sim, &release));
        }
        if p.mv != "NONE" {
            out.push(self.apply_move(sim, &p.mv));
        }
        out
    }

    /// A policy-v3 move: the rule picks the bus (see `Simulation::short_turn_candidate`).
    fn apply_move(&mut self, sim: &mut Simulation, mv: &str) -> ActionOutcome {
        let name = if mv == "SHORT_TURN" { ActionName::ShortTurn } else { ActionName::ExpressSkip };
        let a = Action::new(name);
        if name == ActionName::ShortTurn && sim.t < self.next_short_turn_t {
            return outcome(&a, false, "short_turn_limit", "short-turn limit: one per 10 min");
        }
        match sim.apply_move(mv) {
            Some((bus, stops)) => {
                if name == ActionName::ShortTurn {
                    self.next_short_turn_t = sim.t + SHORT_TURN_COOLDOWN_S;
                }
                let a = Action { bus_id: Some(bus), stops: (stops > 0).then_some(stops as i64), ..a };
                let note =
                    if stops > 0 { format!("skip next {stops} stop(s)") } else { "turn back at the next stop".into() };
                outcome(&a, true, if stops > 0 { "skip_set" } else { "turn_set" }, &note)
            }
            None => outcome(&a, false, "no_bus_for_move", "no bus fits this move right now"),
        }
    }

    /// Placebo arm: same moments, same option lists, random choices, no LLM.
    fn apply_placebo(&mut self, sim: &mut Simulation, triggers: Vec<String>) {
        let pick = |rng: &mut Rng, n: usize| ((rng.f64() * n as f64) as usize).min(n - 1);
        let mut standby_options = vec!["NONE"];
        if sim.standby_available() > 0 {
            standby_options.extend(TERMINALS);
        }
        let policy = Policy {
            regime: POLICY_REGIMES[pick(&mut self.rng, POLICY_REGIMES.len())].to_string(),
            hold_target_pct: POLICY_HOLD_TARGETS[pick(&mut self.rng, POLICY_HOLD_TARGETS.len())],
            max_hold_s: POLICY_MAX_HOLDS[pick(&mut self.rng, POLICY_MAX_HOLDS.len())],
            standby: standby_options[pick(&mut self.rng, standby_options.len())].to_string(),
            valid_min: POLICY_VALID_MIN[pick(&mut self.rng, POLICY_VALID_MIN.len())],
            mv: "NONE".into(),
        };
        let actions = self.apply_policy(sim, &policy);
        self.record(DecisionEntry {
            requested_at: sim.clock(),
            applied_at: sim.clock(),
            staleness_min: 0.0,
            triggers,
            latency_ms: 0,
            output_tokens: None,
            rules: Vec::new(),
            assessment: "placebo: random settings".into(),
            actions,
            policy: Some(policy),
            mode: LlmMode::Placebo.as_str(),
            prompt_version: prompt_version(LlmMode::Placebo),
            error: None,
        });
    }

    /// Validate one action against the current state, then apply it.
    pub fn apply(&mut self, sim: &mut Simulation, a: &Action) -> ActionOutcome {
        match a.action {
            ActionName::NoAction => return outcome(a, true, "ok", ""),
            ActionName::DispatchStandby => {
                let terminal = a.terminal.as_deref().unwrap_or_default();
                if sim.corridor.terminal(terminal).is_none() {
                    return outcome(a, false, "unknown_terminal", "unknown terminal");
                }
                if sim.standby_available() == 0 {
                    return outcome(a, false, "no_standby", "no standby bus left");
                }
                let reason: String = format!("LLM: {}", a.reason).chars().take(120).collect();
                sim.dispatch_standby(terminal, "llm", &reason);
                return outcome(a, true, "standby_sent", "");
            }
            _ => {}
        }

        let Some(i) = a.bus_id.as_deref().and_then(|id| sim.bus_index(id)) else {
            return outcome(a, false, "bus_not_in_service", "bus not in service");
        };
        if sim.buses[i].state == BusState::Depot {
            return outcome(a, false, "bus_not_in_service", "bus not in service");
        }
        let corridor = sim.corridor.clone();
        let points = &corridor.points;
        let n = points.len();

        match a.action {
            ActionName::HoldAtStop => {
                let seconds = (a.seconds.unwrap_or(60) as f64).clamp(MIN_LLM_HOLD_S, MAX_LLM_HOLD_S);
                if sim.buses[i].load as f64 > 0.85 * CAPACITY as f64 {
                    return outcome(a, false, "bus_too_full_hold", "bus over 85% full");
                }
                sim.buses[i].forced_hold_s = seconds;
                outcome(a, true, "hold_set", &format!("hold {} s at next departure", seconds as i64))
            }
            ActionName::ExpressSkip => {
                let stops = a.stops.unwrap_or(1).clamp(1, 3) as usize;
                let bus = &sim.buses[i];
                if bus.short_turn {
                    return outcome(a, false, "bus_short_turning", "bus is short-turning");
                }
                if (0..stops).any(|k| points[(bus.next + k) % n].terminal) {
                    return outcome(a, false, "terminal_in_skip", "a terminal is within the skipped stops");
                }
                sim.buses[i].skip_stops = stops as u32;
                outcome(a, true, "skip_set", &format!("skip next {stops} stop(s)"))
            }
            ActionName::ShortTurn => {
                if sim.t < self.next_short_turn_t {
                    return outcome(a, false, "short_turn_limit", "short-turn limit: one per 10 min");
                }
                let bus = &sim.buses[i];
                let next = &points[bus.next];
                if bus.at.is_some() || next.terminal || next.mirror.is_none() {
                    return outcome(a, false, "no_turn_stop", "no intermediate stop ahead to turn at");
                }
                if bus.load as f64 > 0.5 * CAPACITY as f64 {
                    return outcome(a, false, "bus_too_full_turn", "bus over half full; too many transfers");
                }
                let (name, key) = (next.stop().name, next.stop().key);
                let bus = &mut sim.buses[i];
                bus.short_turn = true;
                bus.skip_stops = 0;
                self.next_short_turn_t = sim.t + SHORT_TURN_COOLDOWN_S;
                ActionOutcome {
                    stop: Some(key.into()),
                    ..outcome(a, true, "turn_set", &format!("turn back at {name}"))
                }
            }
            ActionName::NoAction | ActionName::DispatchStandby => unreachable!("handled above"),
        }
    }

    pub fn status(&self) -> &'static str {
        if self.mode == LlmMode::Placebo {
            return "placebo";
        }
        if !self.llm_enabled {
            return "disabled";
        }
        match self.llm_ok {
            None => "waiting for first call",
            Some(true) => "ok",
            Some(false) => "unavailable, rule fallback",
        }
    }
}

fn outcome(a: &Action, applied: bool, code: &'static str, note: &str) -> ActionOutcome {
    ActionOutcome {
        action: a.action,
        bus_id: a.bus_id.clone(),
        terminal: a.terminal.clone(),
        seconds: a.seconds,
        stops: a.stops,
        reason: a.reason.clone(),
        applied,
        code,
        note: note.to_string(),
        stop: None,
    }
}
