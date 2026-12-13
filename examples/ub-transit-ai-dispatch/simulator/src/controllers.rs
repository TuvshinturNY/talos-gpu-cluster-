//! Dispatch strategies, one per simulation mode.
//!
//! * A `Static`: fixed spacing at the start, then no control. The baseline that bunches.
//! * B `Headway`: deterministic rules. Hold a bus at its stop until the bus ahead is far
//!   enough away, and put a standby bus into a very large gap.
//! * C `Llm`: B's holding rule as a safety layer, plus an LLM supervisor that is asked for
//!   decisions only when something is wrong (jam, bunching, long waits). Its actions pass a
//!   validator before they touch the simulation. If the LLM is slow, wrong or unreachable,
//!   C keeps running on B's rules.

use std::collections::VecDeque;

use serde::Serialize;
use serde_json::Value;

use crate::llm::{Action, ActionName, DispatchResult};
use crate::r1;
use crate::sim::{BusState, CAPACITY, Simulation};

pub const MAX_RULE_HOLD_S: f64 = 180.0;
pub const HOLD_TARGET_FRACTION: f64 = 0.8; // hold until the gap ahead is 80% of the target headway
pub const MAX_LLM_HOLD_S: f64 = 180.0;
pub const MIN_LLM_HOLD_S: f64 = 30.0;
pub const STANDBY_GAP_FACTOR: f64 = 2.2; // a gap this many target headways wide gets a standby bus
pub const STANDBY_COOLDOWN_S: f64 = 600.0;
pub const SHORT_TURN_COOLDOWN_S: f64 = 600.0;
pub const MAX_ACTIONS_PER_DECISION: usize = 3;

#[derive(Default)]
pub enum Controller {
    #[default]
    Static,
    Headway(Headway),
    Llm(LlmAssisted),
}

impl Controller {
    pub fn key(&self) -> &'static str {
        match self {
            Controller::Static => "A",
            Controller::Headway(_) => "B",
            Controller::Llm(_) => "C",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Controller::Static => "A · Static schedule",
            Controller::Headway(_) => "B · Rule-based headway control",
            Controller::Llm(_) => "C · LLM-assisted dispatch",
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
                "Mode B's holding rule plus an LLM supervisor (Ollama) that is called on anomalies and may hold, \
                 express, short-turn or dispatch standby buses. Falls back to mode B's rules."
            }
        }
    }

    pub fn reset(&mut self) {
        match self {
            Controller::Static => {}
            Controller::Headway(h) => h.reset(),
            Controller::Llm(l) => l.reset(),
        }
    }

    /// Seconds to hold bus `i` before it leaves its current stop.
    pub fn hold_seconds(&self, sim: &Simulation, i: usize) -> f64 {
        match self {
            Controller::Static => 0.0,
            Controller::Headway(_) | Controller::Llm(_) => forward_headway_hold(sim, i),
        }
    }

    /// Called once per simulated minute.
    pub fn periodic(&mut self, sim: &mut Simulation) {
        match self {
            Controller::Static => {}
            Controller::Headway(h) => h.periodic(sim),
            Controller::Llm(l) => l.periodic(sim),
        }
    }
}

/// Forward-headway holding: wait until the bus ahead is far enough away. Applied to every bus
/// of a bunch in turn, this spreads the bunch out from the front.
fn forward_headway_hold(sim: &Simulation, i: usize) -> f64 {
    let Some((ahead_m, _)) = sim.gaps_m()[i] else { return 0.0 };
    let ahead = sim.m_to_min(ahead_m) * 60.0;
    let target = HOLD_TARGET_FRACTION * sim.target_headway_s();
    if ahead < target { (target - ahead).min(MAX_RULE_HOLD_S) } else { 0.0 }
}

// --------------------------------------------------------------------------- mode B
pub struct Headway {
    pub standby_rule: bool,
    next_standby_t: f64,
}

impl Headway {
    pub fn new(standby_rule: bool) -> Self {
        Headway { standby_rule, next_standby_t: 0.0 }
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
        if sim.m_to_min(gap) * 60.0 < STANDBY_GAP_FACTOR * sim.target_headway_s() {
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
    pub rules: Vec<String>,
    pub assessment: String,
    pub actions: Vec<ActionOutcome>,
    pub error: Option<String>,
}

pub struct LlmAssisted {
    pub llm_enabled: bool,
    pub cooldown_s: f64,
    pub freeze_risk_wait_min: f64,
    pub base: Headway,
    pub pending: Option<DispatchRequest>,
    pub in_flight: bool,
    pub last_request_t: f64,
    pub llm_ok: Option<bool>, // None until the first answer
    pub decisions: VecDeque<DecisionEntry>,
    next_short_turn_t: f64,
}

impl LlmAssisted {
    pub fn new(llm_enabled: bool, cooldown_s: f64, freeze_risk_wait_min: f64) -> Self {
        LlmAssisted {
            llm_enabled,
            cooldown_s,
            freeze_risk_wait_min,
            base: Headway::new(false),
            pending: None,
            in_flight: false,
            last_request_t: f64::NEG_INFINITY,
            llm_ok: None,
            decisions: VecDeque::new(),
            next_short_turn_t: 0.0,
        }
    }

    fn reset(&mut self) {
        *self = LlmAssisted::new(self.llm_enabled, self.cooldown_s, self.freeze_risk_wait_min);
    }

    fn periodic(&mut self, sim: &mut Simulation) {
        if !self.llm_enabled || self.llm_ok == Some(false) {
            self.base.standby_into_largest_gap(sim, "fallback", "fallback rule: LLM unavailable");
        }
        if !self.llm_enabled || self.in_flight || sim.t - self.last_request_t < self.cooldown_s {
            return;
        }
        let triggers = self.triggers(sim);
        if !triggers.is_empty() {
            self.pending =
                Some(DispatchRequest { telemetry: sim.telemetry(&triggers), requested_at_s: sim.t, triggers });
            self.in_flight = true;
            self.last_request_t = sim.t;
        }
    }

    pub fn triggers(&self, sim: &Simulation) -> Vec<String> {
        let k = sim.kpis();
        let mut found = Vec::new();
        if sim.jam_active() {
            found.push("traffic jam active".to_string());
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

    /// Apply an LLM answer. Called by the runner between simulation steps.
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
            rules,
            assessment: String::new(),
            actions: Vec::new(),
            error: result.error.clone(),
        };
        match (&result.decision, &result.error) {
            (Some(decision), None) => {
                self.llm_ok = Some(true);
                entry.assessment = decision.assessment.clone();
                for (n, action) in decision.actions.iter().enumerate() {
                    let outcome = if n >= MAX_ACTIONS_PER_DECISION {
                        outcome(action, false, "too_many", "more than 3 actions")
                    } else {
                        self.apply(sim, action)
                    };
                    entry.actions.push(outcome);
                }
            }
            _ => {
                self.llm_ok = Some(false);
                entry.assessment = "LLM unavailable: mode B rules stay in charge.".into();
            }
        }
        self.decisions.push_front(entry.clone());
        self.decisions.truncate(25);
        entry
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
