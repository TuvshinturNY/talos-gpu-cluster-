//! Discrete-time bus-corridor simulation. Pure Rust, CPU only, deterministic for a given
//! seed and controller.
//!
//! One `Simulation` runs one dispatch mode. The runner advances three of them in lock step
//! with the same seed, so they see identical passenger arrivals and the same traffic jam;
//! only the controller differs.
//!
//! Model, kept deliberately simple:
//! * Buses run a loop with no overtaking; a bus stops `MIN_GAP_M` behind the bus ahead.
//! * Dwell time grows with riders boarding and alighting. A late bus finds more people
//!   waiting, dwells longer and falls further behind, while the bus behind it finds fewer and
//!   catches up. That feedback is what causes bus bunching.
//! * Cold slows driving and boarding.
//! * Jams cut speed on road segments and crowds raise passenger arrivals, as the run's
//!   [`Scenario`] says.

use std::collections::VecDeque;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};

use crate::config::Settings;
use crate::controllers::Controller;
use crate::corridor::{Corridor, Dir};
use crate::rng::Rng;
use crate::scenario::Scenario;
use crate::{r1, r2};

pub const BASE_SPEED_MS: f64 = 24.0 / 3.6; // free-flow average speed in traffic, before the cold penalty
pub const MIN_GAP_M: f64 = 15.0; // closest a bus can follow another
pub const BUNCH_GAP_M: f64 = 300.0; // two buses this close count as bunched
pub const CAPACITY: u32 = 80;
pub const DWELL_BASE_S: f64 = 12.0; // doors, kneeling, pulling in and out
pub const BOARD_S_PER_PAX: f64 = 2.5; // at 0 °C; scaled up for heavy winter clothing
pub const ALIGHT_S_PER_PAX: f64 = 1.2;
pub const LAYOVER_S: f64 = 60.0; // minimum terminal layover
pub const STANDBY_LAYOVER_S: f64 = 30.0;
pub const SAMPLE_EVERY_S: f64 = 60.0;
pub const PERIODIC_EVERY_S: f64 = 60.0;
pub const RUSH_START_MIN: i64 = 7 * 60 + 30; // the classic scenario starts at 07:30

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BusState {
    Run,
    Dwell,
    Hold,
    Layover,
    Depot,
}

impl BusState {
    pub fn is_stopped(self) -> bool {
        matches!(self, BusState::Dwell | BusState::Hold | BusState::Layover)
    }
}

#[derive(Clone, Debug)]
pub struct Bus {
    pub id: String,
    pub pos: f64,
    pub rng: Rng,
    pub state: BusState,
    pub timer: f64,
    pub load: u32,
    pub noise: f64,         // per-segment speed variation
    pub next: usize,        // index of the next stop point to reach
    pub at: Option<usize>,  // stop point index while stopped
    pub forced_hold_s: f64, // set by the LLM dispatcher; replaces the rule hold once
    pub skip_stops: u32,    // express: stop points to pass without serving
    pub short_turn: bool,   // turn back at the next intermediate stop
    pub standby: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Counters {
    pub boarded: u64,
    pub delivered: u64,
    pub total_wait_s: f64,
    pub holds: u64,
    pub hold_s: f64,
    pub skipped_stops: u64,
    pub short_turns: u64,
    pub transfers: u64,
    pub standby_dispatched: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub t_s: i64,
    pub kind: String,
    pub bus: String,
    /// Stop key where it happened, so UIs can show the stop name in their own language.
    pub stop: &'static str,
    /// Riders affected (short-turn transfers), if any.
    pub riders: Option<u32>,
    /// Who decided: "rule", "fallback" or "llm" for standby buses; "llm" for short-turns.
    pub source: &'static str,
    /// English description, for logs.
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SeriesPoint {
    pub t_min: f64,
    pub max_wait_min: f64,
    pub bunched: usize,
    pub headway_cv: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Kpis {
    pub max_wait_min: f64,
    pub max_wait_east_min: f64,
    pub max_wait_west_min: f64,
    pub mean_wait_min: f64,
    pub waiting: usize,
    pub freeze_risk_riders: usize,
    pub bunched_buses: usize,
    pub headway_cv: f64,
    pub target_headway_min: f64,
    pub delivered: u64,
    pub in_service: usize,
    pub standby_available: usize,
    pub holds: u64,
    pub hold_min: f64,
    pub skipped_stops: u64,
    pub short_turns: u64,
    pub transfers: u64,
    pub standby_dispatched: u64,
}

#[derive(Clone)]
pub struct Simulation {
    pub settings: Arc<Settings>,
    pub corridor: Arc<Corridor>,
    pub controller: Controller,
    pub t: f64,
    pub counters: Counters,
    pub events: VecDeque<Event>,
    pub series: Vec<SeriesPoint>,
    pub speed_factor: f64,
    pub board_s: f64,
    pub scenario: Scenario,
    pub queues: Vec<VecDeque<f64>>, // arrival times of waiting riders, oldest first
    pub buses: Vec<Bus>,
    pub cycle_s: f64,
    arrival_rngs: Vec<Rng>,
    next_sample: f64,
    next_periodic: f64,
}

impl Simulation {
    pub fn new(settings: Arc<Settings>, corridor: Arc<Corridor>, controller: Controller) -> Self {
        let scenario = Scenario::from_settings(&settings, &corridor);
        let mut sim = Simulation {
            settings,
            corridor,
            controller,
            t: 0.0,
            counters: Counters::default(),
            events: VecDeque::new(),
            series: Vec::new(),
            speed_factor: 1.0,
            board_s: BOARD_S_PER_PAX,
            scenario,
            queues: Vec::new(),
            buses: Vec::new(),
            cycle_s: 1.0,
            arrival_rngs: Vec::new(),
            next_sample: 0.0,
            next_periodic: PERIODIC_EVERY_S,
        };
        sim.reset();
        sim
    }

    // ------------------------------------------------------------------ setup
    pub fn reset(&mut self) {
        let s = self.settings.clone();
        let c = self.corridor.clone();
        self.t = 0.0;
        self.counters = Counters::default();
        self.events.clear();
        self.series.clear();
        self.next_sample = 0.0;
        self.next_periodic = PERIODIC_EVERY_S;

        let cold = (-s.outside_temp_c).max(0.0);
        self.speed_factor = (1.0 - cold / 300.0).max(0.75); // -30 °C -> 0.90
        self.board_s = BOARD_S_PER_PAX * (1.0 + cold / 60.0); // -30 °C -> 3.75 s per rider

        self.scenario = Scenario::from_settings(&s, &c);

        // One random stream per platform: arrivals do not depend on what the buses do.
        self.queues = c.points.iter().map(|_| VecDeque::new()).collect();
        self.arrival_rngs = c.points.iter().map(|p| Rng::new(s.seed * 1000 + p.index as u64)).collect();

        let n = s.fleet_size.max(1);
        self.buses.clear();
        for i in 0..n {
            let pos = (i as f64 * c.loop_m / n as f64 + 50.0) % c.loop_m;
            let mut rng = Rng::new(s.seed * 7919 + i as u64);
            let noise = rng.uniform(0.9, 1.1);
            self.buses.push(Bus {
                id: format!("B{:02}", i + 1),
                pos,
                rng,
                state: BusState::Run,
                timer: 0.0,
                load: 0,
                noise,
                next: self.next_point_after(pos),
                at: None,
                forced_hold_s: 0.0,
                skip_stops: 0,
                short_turn: false,
                standby: false,
            });
        }
        for j in 0..s.standby_buses {
            self.buses.push(Bus {
                id: format!("S{}", j + 1),
                pos: 0.0,
                rng: Rng::new(s.seed * 104_729 + j as u64),
                state: BusState::Depot,
                timer: 0.0,
                load: 0,
                noise: 1.0,
                next: 0,
                at: None,
                forced_hold_s: 0.0,
                skip_stops: 0,
                short_turn: false,
                standby: true,
            });
        }
        self.cycle_s = self.estimate_cycle_s(n);
        self.controller.reset();
    }

    /// Nominal round-trip time, used to turn distance gaps into time headways.
    fn estimate_cycle_s(&self, n: usize) -> f64 {
        let c = &self.corridor;
        let travel = c.loop_m / (BASE_SPEED_MS * self.speed_factor);
        let mut cycle = travel + c.points.len() as f64 * 40.0;
        for _ in 0..20 {
            let headway = cycle / n as f64;
            let dwell: f64 =
                c.points.iter().map(|p| DWELL_BASE_S + p.rate_per_min / 60.0 * headway * self.board_s).sum();
            cycle = travel + dwell + 2.0 * LAYOVER_S;
        }
        cycle
    }

    fn next_point_after(&self, pos: f64) -> usize {
        let pts = &self.corridor.points;
        pts.iter().position(|p| p.pos > pos).unwrap_or(0)
    }

    // ------------------------------------------------------------- queries
    pub fn jam_active(&self) -> bool {
        self.scenario.jam_active(self.t)
    }

    /// Whether loop position `pos` is inside an active jam.
    pub fn in_jam(&self, pos: f64) -> bool {
        self.scenario.speed_at(pos, self.t) < 1.0
    }

    /// Replace everything random that has not happened yet (passenger arrivals, driving noise and
    /// future scenario events) with a fresh draw. Used by the judge to play decisions out against
    /// futures that are consistent with what is known now.
    pub fn resample_future(&mut self, seed: u64) {
        self.scenario = self.scenario.resampled_after(self.t, seed, self.settings.sim_duration_min, &self.corridor);
        for (k, rng) in self.arrival_rngs.iter_mut().enumerate() {
            *rng = Rng::new(seed.wrapping_mul(1_000_003).wrapping_add(k as u64));
        }
        for (k, bus) in self.buses.iter_mut().enumerate() {
            bus.rng = Rng::new(seed.wrapping_mul(7_919).wrapping_add(500 + k as u64));
        }
    }

    /// Indices of buses in service, in loop order.
    pub fn in_service_order(&self) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.buses.len()).filter(|&i| self.buses[i].state != BusState::Depot).collect();
        idx.sort_by(|&a, &b| self.buses[a].pos.total_cmp(&self.buses[b].pos));
        idx
    }

    pub fn in_service_count(&self) -> usize {
        self.buses.iter().filter(|b| b.state != BusState::Depot).count()
    }

    pub fn standby_available(&self) -> usize {
        self.buses.iter().filter(|b| b.state == BusState::Depot).count()
    }

    pub fn bus_index(&self, id: &str) -> Option<usize> {
        self.buses.iter().position(|b| b.id == id)
    }

    pub fn target_headway_s(&self) -> f64 {
        self.cycle_s / self.in_service_count().max(1) as f64
    }

    pub fn m_to_min(&self, metres: f64) -> f64 {
        metres / self.corridor.loop_m * self.cycle_s / 60.0
    }

    /// (gap ahead, gap behind) in metres, indexed by bus index; `None` for buses in the depot.
    pub fn gaps_m(&self) -> Vec<Option<(f64, f64)>> {
        let order = self.in_service_order();
        let loop_m = self.corridor.loop_m;
        let n = order.len();
        let mut out = vec![None; self.buses.len()];
        for (k, &i) in order.iter().enumerate() {
            if n == 1 {
                out[i] = Some((loop_m, loop_m));
                continue;
            }
            let ahead = (self.buses[order[(k + 1) % n]].pos - self.buses[i].pos).rem_euclid(loop_m);
            let behind = (self.buses[i].pos - self.buses[order[(k + n - 1) % n]].pos).rem_euclid(loop_m);
            out[i] = Some((ahead, behind));
        }
        out
    }

    // ------------------------------------------------------------------- step
    pub fn step(&mut self, dt: f64) {
        self.t += dt;
        self.arrivals(dt);

        let order = self.in_service_order();
        let n = order.len();
        for (k, &i) in order.iter().enumerate() {
            if self.buses[i].state.is_stopped() {
                self.buses[i].timer -= dt;
                if self.buses[i].timer <= 0.0 {
                    self.depart(i);
                }
            } else {
                self.move_bus(i, order[(k + 1) % n], dt);
            }
        }

        if self.t >= self.next_periodic {
            self.next_periodic += PERIODIC_EVERY_S;
            // The controller may change the simulation (standby buses), so take it out first.
            let mut controller = std::mem::take(&mut self.controller);
            controller.periodic(self);
            self.controller = controller;
        }
        if self.t >= self.next_sample {
            self.next_sample += SAMPLE_EVERY_S;
            let k = self.kpis();
            self.series.push(SeriesPoint {
                t_min: r1(self.t / 60.0),
                max_wait_min: k.max_wait_min,
                bunched: k.bunched_buses,
                headway_cv: k.headway_cv,
            });
        }
    }

    fn arrivals(&mut self, dt: f64) {
        let t = self.t;
        let scenario = &self.scenario;
        for ((p, q), rng) in self.corridor.points.iter().zip(self.queues.iter_mut()).zip(self.arrival_rngs.iter_mut()) {
            if p.rate_per_min <= 0.0 {
                continue;
            }
            // Bernoulli thinning of a Poisson process; rates are low enough for dt = 1 s.
            if rng.f64() < p.rate_per_min * scenario.demand_factor(p, t) / 60.0 * dt {
                q.push_back(t);
            }
        }
    }

    fn move_bus(&mut self, i: usize, leader: usize, dt: f64) {
        let c = self.corridor.clone();
        let bus = &self.buses[i];
        let v = BASE_SPEED_MS * self.speed_factor * bus.noise * self.scenario.speed_at(bus.pos, self.t);
        let mut step = v * dt;
        if leader != i {
            let gap = (self.buses[leader].pos - bus.pos).rem_euclid(c.loop_m);
            step = step.min((gap - MIN_GAP_M).max(0.0));
        }
        let point = &c.points[bus.next];
        let to_stop = (point.pos - bus.pos).rem_euclid(c.loop_m);
        if step >= to_stop {
            self.buses[i].pos = point.pos;
            self.arrive(i, point.index);
        } else {
            self.buses[i].pos = (bus.pos + step).rem_euclid(c.loop_m);
        }
    }

    fn arrive(&mut self, i: usize, point_index: usize) {
        let c = self.corridor.clone();
        let mut point = &c.points[point_index];
        if self.buses[i].skip_stops > 0 && !point.terminal {
            self.buses[i].skip_stops -= 1;
            self.counters.skipped_stops += 1;
            self.buses[i].next = (point.index + 1) % c.points.len();
            return;
        }

        let load = self.buses[i].load;
        let alighted = if point.terminal { load } else { (load as f64 * point.alight_frac + 0.5) as u32 };
        self.buses[i].load -= alighted;
        self.counters.delivered += alighted as u64;

        if self.buses[i].short_turn
            && let Some(mirror) = point.mirror
        {
            // Riders still on board get off and wait for the next bus in their direction.
            let transfer = self.buses[i].load;
            self.buses[i].load = 0;
            let t = self.t;
            self.queues[point.index].extend(std::iter::repeat_n(t, transfer as usize)); // stays sorted
            self.counters.transfers += transfer as u64;
            self.counters.short_turns += 1;
            self.buses[i].short_turn = false;
            let text = format!("turned back at {}, {transfer} riders transferred", point.stop().name);
            self.event("SHORT_TURN", i, point.stop().key, Some(transfer), "llm", text);
            point = &c.points[mirror];
            self.buses[i].pos = point.pos;
        }

        let boarded = self.board(i, point.index);
        let dwell = DWELL_BASE_S + boarded as f64 * self.board_s + alighted as f64 * ALIGHT_S_PER_PAX;
        let bus = &mut self.buses[i];
        if point.terminal {
            bus.state = BusState::Layover;
            bus.timer = dwell.max(LAYOVER_S);
        } else {
            bus.state = BusState::Dwell;
            bus.timer = dwell;
        }
        bus.at = Some(point.index);
    }

    fn board(&mut self, i: usize, point_index: usize) -> u32 {
        let t = self.t;
        let room = (CAPACITY - self.buses[i].load) as usize;
        let q = &mut self.queues[point_index];
        let n = room.min(q.len());
        for arrival in q.drain(..n) {
            self.counters.total_wait_s += t - arrival;
        }
        self.buses[i].load += n as u32;
        self.counters.boarded += n as u64;
        n as u32
    }

    fn depart(&mut self, i: usize) {
        let point_index = self.buses[i].at.expect("a stopped bus has a stop point");
        if self.buses[i].state == BusState::Hold {
            self.board(i, point_index); // riders who arrived during the hold get on
        } else {
            let forced = self.buses[i].forced_hold_s;
            let hold = if forced > 0.0 { forced } else { self.controller.hold_seconds(self, i) };
            self.buses[i].forced_hold_s = 0.0;
            if hold > 0.0 {
                let bus = &mut self.buses[i];
                bus.state = BusState::Hold;
                bus.timer = hold;
                self.counters.holds += 1;
                self.counters.hold_s += hold;
                return;
            }
        }
        let n = self.corridor.points.len();
        let bus = &mut self.buses[i];
        bus.state = BusState::Run;
        bus.at = None;
        bus.next = (point_index + 1) % n;
        bus.noise = bus.rng.uniform(0.85, 1.15);
    }

    // ---------------------------------------------------------------- actions
    pub fn dispatch_standby(&mut self, terminal_key: &str, source: &'static str, reason: &str) -> bool {
        let c = self.corridor.clone();
        let (Some(point), Some(i)) =
            (c.terminal(terminal_key), self.buses.iter().position(|b| b.state == BusState::Depot))
        else {
            return false;
        };
        {
            let bus = &mut self.buses[i];
            bus.pos = point.pos;
            bus.at = Some(point.index);
            bus.load = 0;
            bus.state = BusState::Layover;
            bus.timer = STANDBY_LAYOVER_S;
            bus.noise = bus.rng.uniform(0.9, 1.1);
        }
        self.board(i, point.index);
        self.counters.standby_dispatched += 1;
        let text = format!("entered service at {}: {reason}", point.stop().name);
        self.event("DISPATCH_STANDBY", i, point.stop().key, None, source, text);
        true
    }

    /// Start the demo jam (eastbound, Sapporo to 10th Khoroolol) now, replacing jams not yet started.
    pub fn inject_jam(&mut self) {
        let t = self.t;
        self.scenario.jams.retain(|j| j.start_s <= t);
        self.scenario.jams.push(crate::scenario::Jam {
            from: crate::corridor::JAM_FROM_STOP,
            to: crate::corridor::JAM_TO_STOP,
            dir: Dir::East,
            start_s: t,
            end_s: t + self.settings.jam_duration_min.max(1.0) * 60.0,
            speed_factor: self.settings.jam_speed_factor,
            source: crate::scenario::Source::Manual,
            zone: self.corridor.jam_zone,
        });
    }

    fn event(
        &mut self,
        kind: &str,
        bus: usize,
        stop: &'static str,
        riders: Option<u32>,
        source: &'static str,
        text: String,
    ) {
        self.events.push_front(Event {
            t_s: self.t.round() as i64,
            kind: kind.into(),
            bus: self.buses[bus].id.clone(),
            stop,
            riders,
            source,
            text,
        });
        self.events.truncate(40);
    }

    // ---------------------------------------------------------------- metrics
    /// (riders waiting, longest wait in minutes) at one platform.
    pub fn waits(&self, point_index: usize) -> (usize, f64) {
        let q = &self.queues[point_index];
        (q.len(), q.front().map_or(0.0, |a| (self.t - a) / 60.0))
    }

    pub fn kpis(&self) -> Kpis {
        let s = &self.settings;
        let threshold_t = self.t - s.freeze_risk_wait_min * 60.0;
        let (mut max_e, mut max_w) = (0.0f64, 0.0f64);
        let (mut waiting, mut freeze_risk) = (0usize, 0usize);
        for (p, q) in self.corridor.points.iter().zip(&self.queues) {
            waiting += q.len();
            if let Some(first) = q.front() {
                let w = (self.t - first) / 60.0;
                match p.dir {
                    Dir::East => max_e = max_e.max(w),
                    Dir::West => max_w = max_w.max(w),
                }
                freeze_risk += q.partition_point(|&a| a < threshold_t);
            }
        }

        let gaps: Vec<(f64, f64)> = self.gaps_m().into_iter().flatten().collect();
        let gap_min: Vec<f64> = gaps.iter().map(|g| self.m_to_min(g.0)).collect();
        let mean = gap_min.iter().sum::<f64>() / gap_min.len().max(1) as f64;
        let var = gap_min.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gap_min.len().max(1) as f64;
        let cv = if mean > 0.0 { var.sqrt() / mean } else { 0.0 };
        let bunched = gaps.iter().filter(|g| g.0.min(g.1) < BUNCH_GAP_M).count();
        let c = &self.counters;
        Kpis {
            max_wait_min: r1(max_e.max(max_w)),
            max_wait_east_min: r1(max_e),
            max_wait_west_min: r1(max_w),
            mean_wait_min: if c.boarded > 0 { r1(c.total_wait_s / c.boarded as f64 / 60.0) } else { 0.0 },
            waiting,
            freeze_risk_riders: freeze_risk,
            bunched_buses: bunched,
            headway_cv: r2(cv),
            target_headway_min: r1(self.target_headway_s() / 60.0),
            delivered: c.delivered,
            in_service: self.in_service_count(),
            standby_available: self.standby_available(),
            holds: c.holds,
            hold_min: r1(c.hold_s / 60.0),
            skipped_stops: c.skipped_stops,
            short_turns: c.short_turns,
            transfers: c.transfers,
            standby_dispatched: c.standby_dispatched,
        }
    }

    pub fn clock(&self) -> String {
        crate::scenario::hhmm(self.scenario.clock_min(self.t))
    }

    pub fn location(&self, i: usize) -> String {
        let pts = &self.corridor.points;
        let b = &self.buses[i];
        match b.at {
            Some(at) => format!("at {}", pts[at].stop().name),
            None => {
                let prev = &pts[(b.next + pts.len() - 1) % pts.len()];
                format!("between {} and {}", prev.stop().name, pts[b.next].stop().name)
            }
        }
    }

    /// Compact, LLM-facing view of the corridor. Times in minutes, loads in percent.
    pub fn telemetry(&self, triggers: &[String]) -> Value {
        let c = &self.corridor;
        let s = &self.settings;
        let gaps = self.gaps_m();
        let k = self.kpis();
        let mut stops: Vec<(f64, Value)> = c
            .points
            .iter()
            .filter_map(|p| {
                let (waiting, wait_min) = self.waits(p.index);
                (waiting > 0).then(|| {
                    (
                        wait_min,
                        json!({"stop": p.stop().name, "direction": p.dir.word(), "waiting": waiting,
                                      "longest_wait_min": r1(wait_min)}),
                    )
                })
            })
            .collect();
        stops.sort_by(|a, b| b.0.total_cmp(&a.0));
        let buses: Vec<Value> = self
            .in_service_order()
            .into_iter()
            .map(|i| {
                let b = &self.buses[i];
                let (ahead, behind) = gaps[i].unwrap_or((0.0, 0.0));
                json!({
                    "id": b.id, "direction": c.direction_at(b.pos).word(), "location": self.location(i),
                    "status": b.state, "load_pct": (100 * b.load / CAPACITY),
                    "gap_ahead_min": r1(self.m_to_min(ahead)), "gap_behind_min": r1(self.m_to_min(behind)),
                    "in_jam": self.in_jam(b.pos),
                })
            })
            .collect();
        json!({
            "sim_clock": self.clock(),
            "outside_temp_c": s.outside_temp_c,
            "triggers": triggers,
            "target_headway_min": k.target_headway_min,
            "jam": match self.scenario.jams.iter().find(|j| j.active(self.t)) {
                Some(j) => json!({"active": true, "segment": j.segment(), "direction": j.dir.word(),
                                  "speed_factor": r2(j.speed_factor), "minutes_remaining": r1((j.end_s - self.t) / 60.0)}),
                None => json!({"active": false, "segment": "Sapporo -> 10th Khoroolol", "direction": "eastbound",
                               "speed_factor": s.jam_speed_factor, "minutes_remaining": 0.0}),
            },
            "kpis": {
                "max_wait_east_min": k.max_wait_east_min, "max_wait_west_min": k.max_wait_west_min,
                "freeze_risk_riders": k.freeze_risk_riders, "bunched_buses": k.bunched_buses,
                "headway_cv": k.headway_cv, "in_service": k.in_service, "standby_available": k.standby_available,
            },
            "buses_in_route_order": buses,
            "worst_stops": stops.into_iter().take(5).map(|s| s.1).collect::<Vec<_>>(),
        })
    }

    /// Riders waiting at all stops right now.
    pub fn waiting_now(&self) -> usize {
        self.queues.iter().map(|q| q.len()).sum()
    }

    /// Runs of consecutive buses closer than `BUNCH_GAP_M`, each listed back to front, largest first.
    pub fn bunches(&self) -> Vec<Vec<usize>> {
        let c = &self.corridor;
        let order = self.in_service_order();
        let n = order.len();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        if n == 0 {
            return groups;
        }
        let mut current = vec![order[0]];
        for j in 0..n.saturating_sub(1) {
            let gap = (self.buses[order[j + 1]].pos - self.buses[order[j]].pos).rem_euclid(c.loop_m);
            if gap < BUNCH_GAP_M {
                current.push(order[j + 1]);
            } else {
                if current.len() > 1 {
                    groups.push(current.clone());
                }
                current = vec![order[j + 1]];
            }
        }
        if current.len() > 1 {
            groups.push(current);
        }
        groups.sort_by_key(|g| std::cmp::Reverse(g.len())); // stable: ties keep route order
        groups
    }

    /// The bus a short-turn move would turn back: the rearmost bus of the largest bunch that is
    /// driving towards an intermediate stop and is at most half full (its riders must transfer).
    pub fn short_turn_candidate(&self) -> Option<usize> {
        let pts = &self.corridor.points;
        self.bunches().into_iter().next()?.into_iter().find(|&i| {
            let b = &self.buses[i];
            let next = &pts[b.next];
            b.at.is_none()
                && !b.short_turn
                && !next.terminal
                && next.mirror.is_some()
                && b.load as f64 <= 0.5 * CAPACITY as f64
        })
    }

    /// The bus an express move would send ahead, with how many stops it skips: the lead bus of the
    /// largest bunch, skipping two stops (or one) when no terminal lies within them.
    pub fn express_candidate(&self) -> Option<(usize, u32)> {
        let pts = &self.corridor.points;
        let n = pts.len();
        let lead = *self.bunches().into_iter().next()?.last()?;
        let b = &self.buses[lead];
        if b.short_turn || b.skip_stops > 0 {
            return None;
        }
        (1..=2u32).rev().find(|&k| (0..k as usize).all(|j| !pts[(b.next + j) % n].terminal)).map(|k| (lead, k))
    }

    /// Moves possible right now (always includes "NONE").
    pub fn feasible_moves(&self, short_turn_allowed: bool) -> Vec<&'static str> {
        let mut out = vec!["NONE"];
        if short_turn_allowed && self.short_turn_candidate().is_some() {
            out.push("SHORT_TURN");
        }
        if self.express_candidate().is_some() {
            out.push("EXPRESS");
        }
        out
    }

    /// Carry out a move; returns the bus id and the number of stops skipped (express) if it was applied.
    pub fn apply_move(&mut self, mv: &str) -> Option<(String, u32)> {
        match mv {
            "SHORT_TURN" => {
                let i = self.short_turn_candidate()?;
                self.buses[i].short_turn = true;
                self.buses[i].skip_stops = 0;
                Some((self.buses[i].id.clone(), 0))
            }
            "EXPRESS" => {
                let (i, k) = self.express_candidate()?;
                self.buses[i].skip_stops = k;
                Some((self.buses[i].id.clone(), k))
            }
            _ => None,
        }
    }

    /// Riders who have been waiting at a stop for longer than `seconds`.
    pub fn waiting_longer_than(&self, seconds: f64) -> usize {
        let since = self.t - seconds;
        self.queues.iter().map(|q| q.partition_point(|&a| a < since)).sum()
    }

    /// Riders on board buses that are currently being held at a stop.
    pub fn riders_on_held_buses(&self) -> usize {
        self.buses.iter().filter(|b| b.state == BusState::Hold).map(|b| b.load as usize).sum()
    }

    /// Name of the stop nearest to a loop position.
    pub fn near_stop(&self, pos: f64) -> &'static str {
        let c = &self.corridor;
        let d = c.physical_m(pos);
        crate::corridor::STOPS
            .iter()
            .enumerate()
            .min_by(|a, b| (c.stop_dist[a.0] - d).abs().total_cmp(&(c.stop_dist[b.0] - d).abs()))
            .map(|(_, s)| s.name)
            .unwrap_or("")
    }

    /// Compact LLM-facing state for the v2 prompts: what matters, not every bus.
    ///
    /// `extra` is merged in at the top level (budgets, current policy). With `include_buses`
    /// a compact per-bus table is added, which the per-bus actions mode needs.
    pub fn telemetry_v2(&self, triggers: &[String], include_buses: bool, extra: Value) -> Value {
        let c = &self.corridor;
        let s = &self.settings;
        let k = self.kpis();
        let order = self.in_service_order();
        let n = order.len();
        let gaps: Vec<f64> = (0..n)
            .map(|j| (self.buses[order[(j + 1) % n]].pos - self.buses[order[j]].pos).rem_euclid(c.loop_m))
            .collect();

        let groups = self.bunches();
        let bunches: Vec<Value> = groups
            .iter()
            .map(|g| {
                let lead = &self.buses[*g.last().unwrap()];
                json!({"buses": g.iter().map(|&i| self.buses[i].id.clone()).collect::<Vec<_>>(),
                       "direction": c.direction_at(lead.pos).word(), "near": self.near_stop(lead.pos)})
            })
            .collect();

        let mut by_gap: Vec<usize> = (0..n).collect();
        by_gap.sort_by(|a, b| gaps[*b].total_cmp(&gaps[*a]));
        let largest_gaps: Vec<Value> = by_gap
            .iter()
            .take(3)
            .map(|&j| {
                let b = &self.buses[order[j]];
                json!({"behind_bus": b.id, "direction": c.direction_at(b.pos).word(),
                       "starts_near": self.near_stop(b.pos), "gap_min": r1(self.m_to_min(gaps[j]))})
            })
            .collect();

        let mut stops: Vec<(f64, Value)> = c
            .points
            .iter()
            .filter_map(|p| {
                let (waiting, wait_min) = self.waits(p.index);
                (waiting > 0).then(|| {
                    (
                        wait_min,
                        json!({"stop": p.stop().name, "direction": p.dir.word(), "waiting": waiting,
                                      "longest_wait_min": r1(wait_min)}),
                    )
                })
            })
            .collect();
        stops.sort_by(|a, b| b.0.total_cmp(&a.0));

        let mut v = json!({
            "sim_clock": self.clock(),
            "outside_temp_c": s.outside_temp_c,
            "triggers": triggers,
            "target_headway_min": k.target_headway_min,
            "day": self.scenario.day_name(),
            "incidents_now": self.scenario.incidents_json(self.t),
            "usual_next_hour": self.scenario.expected_json(self.t),
            "kpis": {
                "max_wait_east_min": k.max_wait_east_min, "max_wait_west_min": k.max_wait_west_min,
                "freeze_risk_riders": k.freeze_risk_riders, "bunched_buses": k.bunched_buses,
                "headway_cv": k.headway_cv, "in_service": k.in_service, "standby_available": k.standby_available,
            },
            "bunches": bunches,
            "largest_gaps": largest_gaps,
            "worst_stops": stops.into_iter().take(3).map(|s| s.1).collect::<Vec<_>>(),
        });
        if include_buses {
            let gm = self.gaps_m();
            v["bus_fields"] = json!(["id", "dir", "near", "load_pct", "gap_ahead_min", "gap_behind_min", "status"]);
            v["buses"] = json!(
                order
                    .iter()
                    .map(|&i| {
                        let b = &self.buses[i];
                        let (ahead, behind) = gm[i].unwrap_or((0.0, 0.0));
                        json!([
                            b.id,
                            c.direction_at(b.pos).letter(),
                            self.near_stop(b.pos),
                            100 * b.load / CAPACITY,
                            r1(self.m_to_min(ahead)),
                            r1(self.m_to_min(behind)),
                            b.state
                        ])
                    })
                    .collect::<Vec<_>>()
            );
        }
        if let Value::Object(map) = extra {
            for (key, val) in map {
                v[key] = val;
            }
        }
        v
    }

    /// Dashboard view.
    pub fn snapshot(&self) -> Value {
        let c = &self.corridor;
        let gaps = self.gaps_m();
        let buses: Vec<Value> = self
            .in_service_order()
            .into_iter()
            .map(|i| {
                let b = &self.buses[i];
                let (ahead, behind) = gaps[i].unwrap_or((0.0, 0.0));
                json!({
                    "id": b.id, "d_m": r1(c.physical_m(b.pos)), "dir": c.direction_at(b.pos).letter(),
                    "state": b.state, "load": b.load, "load_pct": (100 * b.load / CAPACITY),
                    "bunched": ahead.min(behind) < BUNCH_GAP_M, "gap_ahead_min": r1(self.m_to_min(ahead)),
                    "express": b.skip_stops > 0, "short_turn": b.short_turn, "standby": b.standby,
                    "location": self.location(i),
                })
            })
            .collect();
        let queues: Vec<Value> = c
            .points
            .iter()
            .map(|p| {
                let (waiting, wait_min) = self.waits(p.index);
                json!({"index": p.index, "waiting": waiting, "max_wait_min": r1(wait_min)})
            })
            .collect();
        let from = self.series.len().saturating_sub(240);
        json!({
            "kpis": self.kpis(),
            "buses": buses,
            "queues": queues,
            "series": &self.series[from..],
            "events": self.events.iter().take(15).collect::<Vec<_>>(),
        })
    }
}

pub fn clock_at(t_s: f64) -> String {
    let minutes = RUSH_START_MIN + (t_s / 60.0).floor() as i64;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}
