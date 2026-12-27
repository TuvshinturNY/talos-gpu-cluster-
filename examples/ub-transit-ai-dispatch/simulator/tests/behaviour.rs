//! Behavioural tests: run each mode headless and check the effects the demo claims.
//! Run with `cargo test`.

use std::sync::Arc;

use ub_transit_sim::config::{LlmMode, Settings};
use ub_transit_sim::controllers::{Controller, DispatchRequest, Headway, LlmAssisted};
use ub_transit_sim::corridor::Corridor;
use ub_transit_sim::llm::{Action, ActionName, Decision, DispatchResult, Policy, RequestContext};
use ub_transit_sim::sim::{BusState, Kpis, Simulation};

fn settings() -> Settings {
    Settings { llm_enabled: false, ..Settings::default() }
}

fn new_sim(settings: Settings, controller: Controller) -> Simulation {
    Simulation::new(Arc::new(settings), Arc::new(Corridor::new()), controller)
}

/// Run for `minutes` and return a KPI sample per simulated minute.
fn run(sim: &mut Simulation, minutes: usize) -> Vec<Kpis> {
    let mut samples = Vec::new();
    for t in 1..=minutes * 60 {
        sim.step(1.0);
        if t % 60 == 0 {
            samples.push(sim.kpis());
        }
    }
    samples
}

fn peak_wait(samples: &[Kpis]) -> f64 {
    samples.iter().map(|k| k.max_wait_min).fold(0.0, f64::max)
}

fn mean_cv(samples: &[Kpis]) -> f64 {
    samples.iter().map(|k| k.headway_cv).sum::<f64>() / samples.len() as f64
}

#[test]
fn corridor_geometry() {
    let c = Corridor::new();
    assert_eq!(c.points.len(), 14); // 8 stops: 6 intermediate × 2 directions + 2 terminals
    // OSRM measured the Tavan Shar -> Officers' Palace drive at about 11.7 km.
    assert!(c.length_m > 11_000.0 && c.length_m < 12_500.0, "length {}", c.length_m);
    assert!(c.points.windows(2).all(|w| w[0].pos < w[1].pos));
    for p in c.points.iter().filter(|p| !p.terminal) {
        let m = &c.points[p.mirror.unwrap()];
        assert_eq!(m.stop, p.stop);
        assert_ne!(m.dir, p.dir);
    }
}

#[test]
fn stops_lie_on_the_route() {
    use ub_transit_sim::corridor::{ROUTE, STOPS, haversine_m};
    for s in &STOPS {
        let nearest = ROUTE.iter().map(|p| haversine_m(p.0, p.1, s.lat, s.lon)).fold(f64::INFINITY, f64::min);
        assert!(nearest < 30.0, "{} is {nearest:.0} m from the route", s.key);
    }
}

#[test]
fn arrivals_identical_across_modes() {
    let mut a = new_sim(settings(), Controller::Static);
    let mut b = new_sim(settings(), Controller::Headway(Headway::new(true)));
    run(&mut a, 5);
    run(&mut b, 5);
    let total = |s: &Simulation| s.counters.boarded as usize + s.queues.iter().map(|q| q.len()).sum::<usize>();
    assert_eq!(total(&a), total(&b));
}

#[test]
fn static_schedule_bunches() {
    let mut a = new_sim(settings(), Controller::Static);
    let samples = run(&mut a, 60);
    assert!(samples.iter().map(|k| k.bunched_buses).max().unwrap() >= 4);
    assert!(peak_wait(&samples) > 15.0);
}

#[test]
fn rule_based_control_beats_static() {
    let mut a = new_sim(settings(), Controller::Static);
    let mut b = new_sim(settings(), Controller::Headway(Headway::new(true)));
    let (sa, sb) = (run(&mut a, 90), run(&mut b, 90));
    assert!(mean_cv(&sb) < mean_cv(&sa), "cv A {} B {}", mean_cv(&sa), mean_cv(&sb));
    assert!(peak_wait(&sb) < peak_wait(&sa), "peak A {} B {}", peak_wait(&sa), peak_wait(&sb));
    assert!(b.kpis().delivered > a.kpis().delivered);
}

#[test]
fn no_jam_is_calmer_than_jam() {
    let calm = Settings { jam_duration_min: 0.0, ..settings() };
    let mut with_jam = new_sim(settings(), Controller::Static);
    let mut without = new_sim(calm, Controller::Static);
    assert!(peak_wait(&run(&mut without, 45)) <= peak_wait(&run(&mut with_jam, 45)));
}

#[test]
fn deterministic_for_a_seed() {
    let mut x = new_sim(settings(), Controller::Headway(Headway::new(true)));
    let mut y = new_sim(settings(), Controller::Headway(Headway::new(true)));
    run(&mut x, 30);
    run(&mut y, 30);
    assert_eq!(serde_json::to_string(&x.kpis()).unwrap(), serde_json::to_string(&y.kpis()).unwrap());
}

fn llm_sim() -> Simulation {
    let mut sim = new_sim(settings(), Controller::Llm(LlmAssisted::new(true, LlmMode::ActionsV1, 60.0, 20.0, 42)));
    run(&mut sim, 10);
    sim
}

fn action(name: ActionName, bus: Option<&str>) -> Action {
    Action { bus_id: bus.map(str::to_string), reason: "test".into(), ..Action::new(name) }
}

fn deliver(sim: &mut Simulation, result: DispatchResult) -> ub_transit_sim::controllers::DecisionEntry {
    let request = DispatchRequest {
        telemetry: sim.telemetry(&["test".into()]),
        requested_at_s: sim.t,
        triggers: vec!["test".into()],
        context: RequestContext {
            mode: LlmMode::ActionsV1,
            bus_ids: vec![],
            standby_available: 0,
            moves: vec!["NONE"],
        },
    };
    let mut controller = std::mem::take(&mut sim.controller);
    let entry = match &mut controller {
        Controller::Llm(l) => l.deliver(sim, &request, &result, vec![]),
        _ => unreachable!(),
    };
    sim.controller = controller;
    entry
}

fn decision(actions: Vec<Action>) -> DispatchResult {
    DispatchResult {
        decision: Some(Decision { assessment: "test".into(), actions, policy: None }),
        latency_ms: 5,
        raw: String::new(),
        error: None,
        output_tokens: None,
        prompt_tokens: None,
        prompt_ms: None,
        output_ms: None,
    }
}

#[test]
fn llm_actions_are_validated() {
    let mut sim = llm_sim();
    let i = (0..sim.buses.len())
        .find(|&i| sim.buses[i].state == BusState::Run && sim.buses[i].load < 60)
        .expect("a moving bus");
    let id = sim.buses[i].id.clone();
    let standby_before = sim.standby_available();
    let mut hold = action(ActionName::HoldAtStop, Some(&id));
    hold.seconds = Some(999);
    let mut standby = action(ActionName::DispatchStandby, None);
    standby.terminal = Some("OFFICERS_PALACE".into());
    let entry = deliver(
        &mut sim,
        decision(vec![hold, action(ActionName::HoldAtStop, Some("B99")), standby, action(ActionName::NoAction, None)]),
    );
    let applied: Vec<bool> = entry.actions.iter().map(|a| a.applied).collect();
    assert_eq!(applied, vec![true, false, true, false]);
    assert_eq!(sim.buses[i].forced_hold_s, 180.0); // clamped to the maximum
    assert_eq!(sim.standby_available(), standby_before - 1);
}

#[test]
fn short_turn_moves_bus_to_other_direction() {
    let mut sim = llm_sim();
    let i = (0..sim.buses.len())
        .find(|&i| {
            let b = &sim.buses[i];
            b.state == BusState::Run && sim.corridor.points[b.next].mirror.is_some() && b.load <= 40
        })
        .expect("a bus that can short-turn");
    let id = sim.buses[i].id.clone();
    let before = sim.corridor.direction_at(sim.buses[i].pos);
    let entry = deliver(&mut sim, decision(vec![action(ActionName::ShortTurn, Some(&id))]));
    assert!(entry.actions[0].applied, "{:?}", entry.actions[0]);
    for _ in 0..1800 {
        sim.step(1.0);
        if sim.counters.short_turns > 0 {
            break;
        }
    }
    assert_eq!(sim.counters.short_turns, 1);
    assert_ne!(sim.corridor.direction_at(sim.buses[i].pos), before);
}

#[test]
fn llm_failure_falls_back_to_rules() {
    let mut sim = llm_sim();
    let failed = DispatchResult {
        decision: None,
        latency_ms: 90_000,
        raw: String::new(),
        error: Some("timeout".into()),
        output_tokens: None,
        prompt_tokens: None,
        prompt_ms: None,
        output_ms: None,
    };
    let entry = deliver(&mut sim, failed);
    assert!(entry.assessment.contains("rules"));
    match &sim.controller {
        Controller::Llm(l) => assert_eq!(l.llm_ok, Some(false)),
        _ => unreachable!(),
    }
}

#[test]
fn telemetry_stays_small() {
    let sim = llm_sim();
    let payload = sim.telemetry(&["test".into()]).to_string();
    assert!(payload.len() < 6_000, "telemetry is {} bytes", payload.len()); // keeps the prompt small for 8 GB
}

// ------------------------------------------------------------------------------------- v2

fn policy_sim(mode: LlmMode) -> Simulation {
    let mut sim = new_sim(settings(), Controller::Llm(LlmAssisted::new(true, mode, 60.0, 20.0, 42)));
    run(&mut sim, 10);
    sim
}

fn deliver_policy(sim: &mut Simulation, policy: Policy) -> ub_transit_sim::controllers::DecisionEntry {
    let request = DispatchRequest {
        telemetry: sim.telemetry_v2(&["test".into()], false, serde_json::json!({})),
        requested_at_s: sim.t,
        triggers: vec!["test".into()],
        context: RequestContext {
            mode: LlmMode::Policy,
            bus_ids: vec![],
            standby_available: sim.standby_available(),
            moves: vec!["NONE"],
        },
    };
    let result = DispatchResult {
        decision: Some(Decision { assessment: "test".into(), actions: vec![], policy: Some(policy) }),
        latency_ms: 5,
        raw: String::new(),
        error: None,
        output_tokens: Some(30),
        prompt_tokens: None,
        prompt_ms: None,
        output_ms: None,
    };
    let mut controller = std::mem::take(&mut sim.controller);
    let entry = match &mut controller {
        Controller::Llm(l) => l.deliver(sim, &request, &result, vec![]),
        _ => unreachable!(),
    };
    sim.controller = controller;
    entry
}

#[test]
fn policy_sets_rule_parameters_until_it_expires() {
    let mut sim = policy_sim(LlmMode::Policy);
    let entry = deliver_policy(
        &mut sim,
        Policy {
            regime: "jam".into(),
            hold_target_pct: 60,
            max_hold_s: 90,
            standby: "OFFICERS_PALACE".into(),
            valid_min: 5,
            mv: "NONE".into(),
        },
    );
    assert_eq!(entry.actions.len(), 1);
    assert!(entry.actions[0].applied, "standby release should apply: {:?}", entry.actions[0]);
    let params = |sim: &Simulation| match &sim.controller {
        Controller::Llm(l) => l.hold_params(sim.t),
        _ => unreachable!(),
    };
    assert_eq!(params(&sim), (0.6, 90.0));
    run(&mut sim, 6); // past the 5-minute validity window
    assert_eq!(params(&sim), (0.8, 180.0));
}

#[test]
fn duplicate_bus_in_one_decision_is_rejected() {
    let mut sim = llm_sim();
    let i = (0..sim.buses.len()).find(|&i| sim.buses[i].state == BusState::Run && sim.buses[i].load < 60).unwrap();
    let id = sim.buses[i].id.clone();
    let mut a = action(ActionName::HoldAtStop, Some(&id));
    a.seconds = Some(30);
    let entry = deliver(&mut sim, decision(vec![a.clone(), a]));
    assert_eq!(entry.actions.iter().map(|o| o.code).collect::<Vec<_>>(), vec!["hold_set", "duplicate_bus"]);
}

#[test]
fn placebo_changes_policy_without_an_llm() {
    let mut sim = policy_sim(LlmMode::Placebo);
    run(&mut sim, 40);
    match &sim.controller {
        Controller::Llm(l) => assert!(!l.decisions.is_empty() && l.pending.is_none()),
        _ => unreachable!(),
    }
}

#[test]
fn telemetry_v2_is_compact() {
    let sim = llm_sim();
    let v1 = sim.telemetry(&["test".into()]).to_string().len();
    let v2 = sim.telemetry_v2(&["test".into()], false, serde_json::json!({})).to_string().len();
    assert!(v2 < v1, "v2 {v2} bytes should be smaller than v1 {v1}");
}

#[test]
fn moves_pick_a_bus_from_the_largest_bunch() {
    // Without control the buses bunch; then both moves should find a bus and change it.
    let mut sim = new_sim(settings(), Controller::Static);
    let mut found = (false, false);
    for _ in 0..90 * 60 {
        sim.step(1.0);
        let moves = sim.feasible_moves(true);
        if !found.0 && moves.contains(&"SHORT_TURN") {
            let mut s = sim.clone();
            let (bus, _) = s.apply_move("SHORT_TURN").expect("short-turn applies");
            assert!(s.buses[s.bus_index(&bus).unwrap()].short_turn);
            found.0 = true;
        }
        if !found.1 && moves.contains(&"EXPRESS") {
            let mut s = sim.clone();
            let (bus, stops) = s.apply_move("EXPRESS").expect("express applies");
            assert!((1..=2).contains(&stops) && s.buses[s.bus_index(&bus).unwrap()].skip_stops == stops);
            found.1 = true;
        }
    }
    assert!(found.0 && found.1, "moves found: {found:?}");
    assert!(!sim.feasible_moves(false).contains(&"SHORT_TURN"));
}

#[test]
fn policy_v3_schema_offers_only_feasible_moves() {
    let ctx = RequestContext {
        mode: LlmMode::PolicyV3,
        bus_ids: vec![],
        standby_available: 0,
        moves: vec!["NONE", "EXPRESS"],
    };
    let schema = ub_transit_sim::llm::schema_for(&ctx);
    assert_eq!(schema["properties"]["move"]["enum"], serde_json::json!(["NONE", "EXPRESS"]));
    assert_eq!(schema["properties"]["standby"]["enum"], serde_json::json!(["NONE"]));
    assert!(schema["required"].as_array().unwrap().contains(&serde_json::json!("move")));
}

#[test]
fn judge_breaks_ties_towards_the_simplest_option() {
    use ub_transit_sim::eval::{judge, judge_tie_tol};
    let mut sim = new_sim(settings(), Controller::Headway(Headway::new(true)));
    run(&mut sim, 75); // near the end of the run, so the rollouts are short
    let j = judge(&sim, &sim.feasible_moves(true));
    let cheapest = j.costs.iter().copied().fold(f64::MAX, f64::min);
    let limit = cheapest * (1.0 + judge_tie_tol());
    assert!(j.best_cost() <= limit, "chosen {} vs limit {limit}", j.best_cost());
    let key = |i: usize| {
        let o = &j.options[i];
        (o.standby != "NONE", o.mv != "NONE", o.hold_target_pct, o.max_hold_s)
    };
    let simplest = (0..j.options.len()).filter(|&i| j.costs[i] <= limit).map(key).min();
    assert_eq!(Some(key(j.best)), simplest);
}

/// The stress-test settings do what they say: slower traffic lengthens the round trip, more demand
/// brings more riders to the stops.
#[test]
fn traffic_speed_and_demand_settings_work() {
    let base = new_sim(settings(), Controller::Static);
    let slow = new_sim(Settings { traffic_kmh: 16.0, ..settings() }, Controller::Static);
    assert!(slow.cycle_s > 1.2 * base.cycle_s, "{} vs {}", slow.cycle_s, base.cycle_s);

    let waiting = |demand_scale| {
        let mut sim = new_sim(Settings { demand_scale, ..settings() }, Controller::Static);
        run(&mut sim, 60);
        let k = sim.kpis();
        k.delivered + k.waiting as u64
    };
    assert!(waiting(1.3) > waiting(1.0));
}
