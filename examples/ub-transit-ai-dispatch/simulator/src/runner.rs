//! Runs the three modes side by side on one accelerated clock.
//!
//! The simulation is synchronous and owned by `Runner`. LLM calls run as separate tokio
//! tasks, so mode C keeps moving while the model thinks, as a real corridor would; the
//! resulting staleness is reported with every decision.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::config::Settings;
use crate::controllers::{Controller, DecisionEntry, DispatchRequest, Headway, LlmAssisted};
use crate::corridor::Corridor;
use crate::knowledge::{Rule, Status};
use crate::llm::DispatchResult;
use crate::rng::Rng;
use crate::sim::{Kpis, Simulation};

pub const SNAPSHOT_EVERY_S: f64 = 300.0;
pub const MODES: [&str; 3] = ["A", "B", "C"];

/// Work the async side must do after a step: at most one LLM request, plus KPI snapshots.
#[derive(Default)]
pub struct StepOutput {
    pub request: Option<(u64, DispatchRequest)>,
    pub snapshots: Vec<(&'static str, f64, Kpis)>,
}

pub struct Runner {
    pub settings: Arc<Settings>,
    pub corridor: Arc<Corridor>,
    pub sims: [Simulation; 3],
    pub generation: u64,
    pub run_id: String,
    /// Simulated seconds per wall-clock second; 0 pauses. Survives restarts of the run.
    pub speed: f64,
    next_snapshot: f64,
}

pub fn build_sims(settings: &Arc<Settings>, corridor: &Arc<Corridor>) -> [Simulation; 3] {
    let s = settings;
    [
        Simulation::new(s.clone(), corridor.clone(), Controller::Static),
        Simulation::new(s.clone(), corridor.clone(), Controller::Headway(Headway::new(true))),
        Simulation::new(
            s.clone(),
            corridor.clone(),
            Controller::Llm(LlmAssisted::new(
                s.llm_enabled,
                s.llm_mode,
                s.llm_cooldown_s,
                s.freeze_risk_wait_min,
                s.seed,
            )),
        ),
    ]
}

fn new_run_id(generation: u64) -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    format!("{:08x}", Rng::new(nanos ^ generation).next_u64() as u32)
}

impl Runner {
    pub fn new(settings: Arc<Settings>) -> Self {
        let corridor = Arc::new(Corridor::new());
        let sims = build_sims(&settings, &corridor);
        let speed = settings.sim_speed;
        let mut r =
            Runner { settings, corridor, sims, generation: 0, run_id: String::new(), speed, next_snapshot: 0.0 };
        r.reset();
        r
    }

    pub fn reset(&mut self) {
        self.generation += 1; // answers to LLM calls from an earlier run are discarded
        self.run_id = new_run_id(self.generation);
        self.sims = build_sims(&self.settings, &self.corridor);
        self.next_snapshot = SNAPSHOT_EVERY_S;
        tracing::info!("run {} started", self.run_id);
    }

    pub fn t(&self) -> f64 {
        self.sims[0].t
    }

    pub fn inject_jam(&mut self) {
        for sim in &mut self.sims {
            sim.inject_jam();
        }
    }

    /// Advance every mode by one simulated second.
    pub fn step(&mut self) -> StepOutput {
        for sim in &mut self.sims {
            sim.step(1.0);
        }
        let mut out = StepOutput::default();
        if let Controller::Llm(llm) = &mut self.sims[2].controller {
            out.request = llm.take_request().map(|r| (self.generation, r));
        }
        if self.t() >= self.next_snapshot {
            self.next_snapshot += SNAPSHOT_EVERY_S;
            for (mode, sim) in MODES.iter().zip(&self.sims) {
                out.snapshots.push((mode, sim.t, sim.kpis()));
            }
        }
        if self.t() >= self.settings.sim_duration_min * 60.0 {
            self.reset();
        }
        out
    }

    /// Apply an LLM answer to mode C, unless the run was restarted in the meantime.
    pub fn deliver(
        &mut self,
        generation: u64,
        request: &DispatchRequest,
        result: &DispatchResult,
        rules: &[Rule],
    ) -> Option<DecisionEntry> {
        if generation != self.generation {
            return None;
        }
        let sim = &mut self.sims[2];
        let mut controller = std::mem::take(&mut sim.controller);
        let entry = match &mut controller {
            Controller::Llm(llm) => {
                Some(llm.deliver(sim, request, result, rules.iter().map(|r| r.title.clone()).collect()))
            }
            _ => None,
        };
        sim.controller = controller;
        entry
    }

    pub fn state(&self, knowledge: Status) -> Value {
        let s = &self.settings;
        let a = &self.sims[0];
        let (llm_status, in_flight, decisions) = match &self.sims[2].controller {
            Controller::Llm(l) => (l.status(), l.in_flight, json!(l.decisions)),
            _ => ("n/a", false, json!([])),
        };
        let modes: serde_json::Map<String, Value> = MODES
            .iter()
            .zip(&self.sims)
            .map(|(key, sim)| {
                let mut v = sim.snapshot();
                v["label"] = json!(sim.controller.label());
                v["description"] = json!(sim.controller.description());
                (key.to_string(), v)
            })
            .collect();
        json!({
            "run_id": self.run_id,
            "sim_time_s": a.t.round(),
            "clock": a.clock(),
            "sim_speed": self.speed,
            "paused": self.speed == 0.0,
            "duration_min": s.sim_duration_min,
            "outside_temp_c": s.outside_temp_c,
            "freeze_risk_wait_min": s.freeze_risk_wait_min,
            "allow_controls": s.allow_controls,
            "jam": match a.scenario.primary_jam() {
                Some(j) => json!({"active": a.jam_active(), "start_s": j.start_s.round(), "end_s": j.end_s.round(),
                                  "speed_factor": j.speed_factor}),
                None => json!({"active": false, "start_s": 0, "end_s": 0, "speed_factor": s.jam_speed_factor}),
            },
            "scenario": {"day": a.scenario.day_name(), "summary": a.scenario.summary()},
            "llm": {"enabled": s.llm_enabled, "model": s.llm_model, "mode": s.llm_mode.as_str(), "llm": llm_status, "in_flight": in_flight,
                    "decisions": decisions},
            "knowledge": knowledge,
            "modes": modes,
        })
    }
}
