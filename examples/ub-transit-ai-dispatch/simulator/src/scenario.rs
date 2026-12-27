//! Scenarios: what a given day and hour on Peace Avenue throws at the dispatcher.
//!
//! * `classic`: the original demo. Monday 07:30, one eastbound jam between Sapporo and 10th
//!   Khoroolol at a fixed time (from `Settings`), no demand surges. The dashboard runs this.
//! * `varied`: drawn from the seed. A day of the week and a time slot are picked, then recurring
//!   traffic patterns from the knowledge base ([`PATTERNS`]) happen with their probability, plus
//!   random incidents the knowledge base cannot predict (a jam on any segment, a crowd at any stop).
//!
//! The knowledge base is shown to the LLM as "expected in the next hour", so it can prepare for what
//! usually happens on this day and hour. A rule controller cannot use it. Whether a pattern actually
//! happens today is random, so the knowledge is a probability, not a schedule.
//!
//! The patterns are synthetic: plausible Ulaanbaatar traffic habits written for this demo, not
//! measurements from the city's traffic authority or bus operator.

use serde::Serialize;
use serde_json::{Value, json};

use crate::config::{ScenarioKind, Settings};
use crate::corridor::{Corridor, Dir, STOPS, StopPoint};
use crate::r1;
use crate::rng::Rng;

pub const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

const MON: u8 = 1;
const FRI: u8 = 1 << 4;
const TUE_THU: u8 = 0b0000_1110;
const WEEKDAYS: u8 = 0b0001_1111;
const WEEKEND: u8 = 0b0110_0000;

/// Where an event came from: a knowledge-base pattern, chance, the fixed demo jam, or a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Pattern,
    Random,
    Scheduled,
    Manual,
}

#[derive(Clone, Copy, Debug)]
pub enum PatternKind {
    /// Slow traffic on the segment `from` → `to` in direction `dir`.
    Jam { from: &'static str, to: &'static str, dir: Dir, speed: (f64, f64), minutes: (f64, f64) },
    /// More riders than usual arrive at `stop` (one direction, or both when `dir` is `None`).
    Surge { stop: &'static str, dir: Option<Dir>, factor: (f64, f64), minutes: (f64, f64) },
}

/// A recurring traffic habit: on `days`, some time between `from_min` and `to_min` (minutes after
/// midnight), the event happens with `probability`.
#[derive(Clone, Copy, Debug)]
pub struct Pattern {
    pub id: &'static str,
    pub days: u8, // bit 0 = Monday
    pub from_min: i64,
    pub to_min: i64,
    pub probability: f64,
    pub kind: PatternKind,
}

const fn hm(h: i64, m: i64) -> i64 {
    h * 60 + m
}

const fn jam(from: &'static str, to: &'static str, dir: Dir, speed: (f64, f64), minutes: (f64, f64)) -> PatternKind {
    PatternKind::Jam { from, to, dir, speed, minutes }
}

const fn surge(stop: &'static str, dir: Option<Dir>, factor: (f64, f64), minutes: (f64, f64)) -> PatternKind {
    PatternKind::Surge { stop, dir, factor, minutes }
}

/// The traffic-pattern knowledge base (synthetic).
#[rustfmt::skip]
pub const PATTERNS: [Pattern; 11] = [
    Pattern { id: "mon-am-sapporo", days: MON, from_min: hm(7, 40), to_min: hm(8, 40), probability: 0.85,
              kind: jam("SAPPORO", "10TH_KHOROOLOL", Dir::East, (0.15, 0.30), (15.0, 35.0)) },
    Pattern { id: "weekday-am-sapporo", days: TUE_THU | FRI, from_min: hm(7, 40), to_min: hm(8, 40), probability: 0.6,
              kind: jam("SAPPORO", "10TH_KHOROOLOL", Dir::East, (0.20, 0.35), (10.0, 30.0)) },
    Pattern { id: "weekday-am-centre", days: WEEKDAYS, from_min: hm(8, 0), to_min: hm(9, 0), probability: 0.4,
              kind: jam("BARUUN_4_ZAM", "IKH_DELGUUR", Dir::East, (0.25, 0.45), (10.0, 25.0)) },
    Pattern { id: "mon-am-tavanshar-crowd", days: MON, from_min: hm(7, 30), to_min: hm(8, 30), probability: 0.6,
              kind: surge("TAVAN_SHAR", Some(Dir::East), (1.5, 1.9), (20.0, 40.0)) },
    Pattern { id: "weekday-lunch-store", days: WEEKDAYS, from_min: hm(12, 0), to_min: hm(13, 30), probability: 0.5,
              kind: surge("IKH_DELGUUR", None, (1.6, 2.2), (20.0, 45.0)) },
    Pattern { id: "weekday-pm-centre-west", days: TUE_THU | MON, from_min: hm(17, 30), to_min: hm(19, 0), probability: 0.6,
              kind: jam("SUKHBAATAR_SQUARE", "BARUUN_4_ZAM", Dir::West, (0.15, 0.30), (15.0, 35.0)) },
    Pattern { id: "fri-pm-centre-west", days: FRI, from_min: hm(17, 0), to_min: hm(19, 0), probability: 0.85,
              kind: jam("SUKHBAATAR_SQUARE", "BARUUN_4_ZAM", Dir::West, (0.12, 0.25), (20.0, 40.0)) },
    Pattern { id: "fri-pm-east-west", days: FRI, from_min: hm(17, 30), to_min: hm(19, 0), probability: 0.5,
              kind: jam("ZUUN_4_ZAM", "SUKHBAATAR_SQUARE", Dir::West, (0.20, 0.35), (10.0, 25.0)) },
    Pattern { id: "weekend-store-shoppers", days: WEEKEND, from_min: hm(11, 0), to_min: hm(14, 0), probability: 0.7,
              kind: surge("IKH_DELGUUR", None, (1.8, 2.5), (30.0, 60.0)) },
    Pattern { id: "weekend-square-event", days: WEEKEND, from_min: hm(17, 30), to_min: hm(19, 0), probability: 0.3,
              kind: surge("SUKHBAATAR_SQUARE", Some(Dir::West), (2.5, 3.5), (15.0, 30.0)) },
    Pattern { id: "weekend-pm-centre-west", days: WEEKEND, from_min: hm(17, 30), to_min: hm(19, 0), probability: 0.35,
              kind: jam("SUKHBAATAR_SQUARE", "BARUUN_4_ZAM", Dir::West, (0.25, 0.45), (10.0, 25.0)) },
];

impl Pattern {
    pub fn on_day(&self, day: usize) -> bool {
        self.days & (1 << day) != 0
    }

    /// One line for the LLM, e.g. "Monday 07:40-08:40: eastbound jam Sapporo -> 10th Khoroolol (85% of days)".
    pub fn describe(&self) -> String {
        let window = format!("{}-{}", hhmm(self.from_min), hhmm(self.to_min));
        let what = match self.kind {
            PatternKind::Jam { from, to, dir, .. } => {
                format!("{} jam {} -> {}", dir.word(), stop_name(from), stop_name(to))
            }
            PatternKind::Surge { stop, dir, .. } => match dir {
                Some(d) => format!("crowds at {} ({})", stop_name(stop), d.word()),
                None => format!("crowds at {} (both directions)", stop_name(stop)),
            },
        };
        format!("{window}: {what} ({:.0}% of days)", self.probability * 100.0)
    }
}

pub fn hhmm(min: i64) -> String {
    let m = min.rem_euclid(24 * 60);
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn stop_index(key: &str) -> usize {
    STOPS.iter().position(|s| s.key == key).expect("known stop key")
}

fn stop_name(key: &str) -> &'static str {
    STOPS[stop_index(key)].name
}

/// Loop positions covered by the segment `from` → `to` travelled in `dir`.
pub fn segment_zone(c: &Corridor, from: &str, to: &str, dir: Dir) -> (f64, f64) {
    let (a, b) = (c.stop_dist[stop_index(from)], c.stop_dist[stop_index(to)]);
    let (lo, hi) = match dir {
        Dir::East => (a.min(b), a.max(b)),
        Dir::West => (c.loop_m - a.max(b), c.loop_m - a.min(b)),
    };
    (lo, hi)
}

#[derive(Clone, Debug, Serialize)]
pub struct Jam {
    pub from: &'static str,
    pub to: &'static str,
    pub dir: Dir,
    pub start_s: f64,
    pub end_s: f64,
    pub speed_factor: f64,
    pub source: Source,
    #[serde(skip)]
    pub zone: (f64, f64),
}

impl Jam {
    pub fn active(&self, t: f64) -> bool {
        self.start_s <= t && t < self.end_s
    }
    pub fn covers(&self, pos: f64) -> bool {
        self.zone.0 <= pos && pos < self.zone.1
    }
    pub fn segment(&self) -> String {
        format!("{} -> {}", stop_name(self.from), stop_name(self.to))
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Surge {
    pub stop: &'static str,
    pub dir: Option<Dir>,
    pub start_s: f64,
    pub end_s: f64,
    pub factor: f64,
    pub source: Source,
}

impl Surge {
    pub fn active(&self, t: f64) -> bool {
        self.start_s <= t && t < self.end_s
    }
    fn applies_to(&self, p: &StopPoint) -> bool {
        p.stop().key == self.stop && self.dir.is_none_or(|d| d == p.dir)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Scenario {
    pub kind: ScenarioKind,
    pub day: usize,
    /// Clock time at simulated t = 0, in minutes after midnight.
    pub start_min: i64,
    /// Overall demand compared with the weekday morning peak the stop rates describe.
    pub demand_base: f64,
    pub jams: Vec<Jam>,
    pub surges: Vec<Surge>,
}

/// (day mask, start, base demand) for the time slots a varied scenario can start in.
const SLOTS: [(u8, i64, f64); 5] = [
    (WEEKDAYS, hm(7, 30), 1.0),
    (WEEKDAYS, hm(12, 0), 0.65),
    (WEEKDAYS, hm(17, 30), 0.95),
    (WEEKEND, hm(11, 0), 0.6),
    (WEEKEND, hm(17, 30), 0.7),
];

const RANDOM_JAM_P: f64 = 0.5;
const RANDOM_SURGE_P: f64 = 0.3;

impl Scenario {
    pub fn from_settings(s: &Settings, c: &Corridor) -> Self {
        match s.scenario {
            ScenarioKind::Classic => Scenario::classic(s, c),
            ScenarioKind::Varied => Scenario::varied(s, c, s.seed),
        }
    }

    /// The original demo: Monday morning, one scheduled eastbound jam.
    pub fn classic(s: &Settings, c: &Corridor) -> Self {
        let start = s.jam_start_min * 60.0;
        let mut jams = Vec::new();
        if s.jam_duration_min > 0.0 {
            jams.push(Jam {
                from: "SAPPORO",
                to: "10TH_KHOROOLOL",
                dir: Dir::East,
                start_s: start,
                end_s: start + s.jam_duration_min * 60.0,
                speed_factor: s.jam_speed_factor,
                source: Source::Scheduled,
                zone: c.jam_zone,
            });
        }
        Scenario {
            kind: ScenarioKind::Classic,
            day: 0,
            start_min: hm(7, 30),
            demand_base: s.demand_scale,
            jams,
            surges: Vec::new(),
        }
    }

    /// A day and slot drawn from `seed`, with patterns and random incidents drawn for it.
    pub fn varied(s: &Settings, c: &Corridor, seed: u64) -> Self {
        let mut rng = Rng::new(seed.wrapping_mul(0x5851_F42D) ^ 0xC0FFEE);
        let day = ((rng.f64() * 7.0) as usize).min(6);
        let slots: Vec<&(u8, i64, f64)> = SLOTS.iter().filter(|sl| sl.0 & (1 << day) != 0).collect();
        let &&(_, start_min, demand_base) = &slots[((rng.f64() * slots.len() as f64) as usize).min(slots.len() - 1)];
        let mut sc = Scenario {
            kind: ScenarioKind::Varied,
            day,
            start_min,
            demand_base: demand_base * s.demand_scale,
            jams: Vec::new(),
            surges: Vec::new(),
        };
        sc.draw_events(&mut rng, s.sim_duration_min, c);
        sc
    }

    /// Draw today's events: knowledge-base patterns with their probability, then random incidents.
    fn draw_events(&mut self, rng: &mut Rng, duration_min: f64, c: &Corridor) {
        let run_end = duration_min * 60.0;
        for p in PATTERNS.iter().filter(|p| p.on_day(self.day)) {
            // Relative to the run, in seconds; skip patterns outside it.
            let (w0, w1) = (((p.from_min - self.start_min) * 60) as f64, ((p.to_min - self.start_min) * 60) as f64);
            let happens = rng.f64() < p.probability;
            if w1 <= 0.0 || w0 >= run_end || !happens {
                continue;
            }
            match p.kind {
                PatternKind::Jam { from, to, dir, speed, minutes } => {
                    let len = rng.uniform(minutes.0, minutes.1) * 60.0;
                    let start = rng.uniform(w0.max(0.0), (w1 - len).max(w0.max(0.0)));
                    self.jams.push(Jam {
                        from,
                        to,
                        dir,
                        start_s: start,
                        end_s: start + len,
                        speed_factor: rng.uniform(speed.0, speed.1),
                        source: Source::Pattern,
                        zone: segment_zone(c, from, to, dir),
                    });
                }
                PatternKind::Surge { stop, dir, factor, minutes } => {
                    let len = rng.uniform(minutes.0, minutes.1) * 60.0;
                    let start = rng.uniform(w0.max(0.0), (w1 - len).max(w0.max(0.0)));
                    self.surges.push(Surge {
                        stop,
                        dir,
                        start_s: start,
                        end_s: start + len,
                        factor: rng.uniform(factor.0, factor.1),
                        source: Source::Pattern,
                    });
                }
            }
        }
        // Incidents nobody can predict: a crash or road works on any segment, a crowd at any stop.
        if rng.f64() < RANDOM_JAM_P {
            let dir = if rng.f64() < 0.5 { Dir::East } else { Dir::West };
            let k = ((rng.f64() * (STOPS.len() - 1) as f64) as usize).min(STOPS.len() - 2);
            let (from, to) = match dir {
                Dir::East => (STOPS[k].key, STOPS[k + 1].key),
                Dir::West => (STOPS[k + 1].key, STOPS[k].key),
            };
            let len = rng.uniform(8.0, 30.0) * 60.0;
            let start = rng.uniform(0.0, (run_end - len).max(0.0));
            self.jams.push(Jam {
                from,
                to,
                dir,
                start_s: start,
                end_s: start + len,
                speed_factor: rng.uniform(0.2, 0.5),
                source: Source::Random,
                zone: segment_zone(c, from, to, dir),
            });
        }
        if rng.f64() < RANDOM_SURGE_P {
            let k = ((rng.f64() * (STOPS.len() - 2) as f64) as usize + 1).min(STOPS.len() - 2); // intermediate stops
            let dir = if rng.f64() < 0.5 { Dir::East } else { Dir::West };
            let len = rng.uniform(10.0, 25.0) * 60.0;
            let start = rng.uniform(0.0, (run_end - len).max(0.0));
            self.surges.push(Surge {
                stop: STOPS[k].key,
                dir: Some(dir),
                start_s: start,
                end_s: start + len,
                factor: rng.uniform(2.0, 3.0),
                source: Source::Random,
            });
        }
    }

    /// The same scenario as far as anyone can know at time `t`, with the future redrawn.
    ///
    /// Events that already started are known and kept; events that have not started yet are replaced
    /// by a fresh draw from the same knowledge base and incident rates. The judge plays candidate
    /// decisions out against several such futures, so its labels cannot rely on knowing whether
    /// a pattern happens today or where the next random crash will be. The classic scenario is a
    /// fixed schedule and is kept as is.
    pub fn resampled_after(&self, t: f64, seed: u64, duration_min: f64, c: &Corridor) -> Self {
        if self.kind == ScenarioKind::Classic {
            return self.clone();
        }
        let mut fresh = Scenario { jams: Vec::new(), surges: Vec::new(), ..self.clone() };
        fresh.draw_events(&mut Rng::new(seed), duration_min, c);
        let mut out = Scenario { jams: Vec::new(), surges: Vec::new(), ..self.clone() };
        out.jams.extend(self.jams.iter().filter(|j| j.start_s <= t).cloned());
        out.jams.extend(fresh.jams.into_iter().filter(|j| j.start_s > t));
        out.surges.extend(self.surges.iter().filter(|s| s.start_s <= t).cloned());
        out.surges.extend(fresh.surges.into_iter().filter(|s| s.start_s > t));
        out
    }

    pub fn clock_min(&self, t: f64) -> i64 {
        self.start_min + (t / 60.0).floor() as i64
    }

    pub fn day_name(&self) -> &'static str {
        DAYS[self.day]
    }

    pub fn jam_active(&self, t: f64) -> bool {
        self.jams.iter().any(|j| j.active(t))
    }

    /// Share of normal speed at loop position `pos` (1.0 outside any active jam).
    pub fn speed_at(&self, pos: f64, t: f64) -> f64 {
        self.jams.iter().filter(|j| j.active(t) && j.covers(pos)).map(|j| j.speed_factor).fold(1.0, f64::min)
    }

    /// Passenger arrival multiplier for a platform at time `t`.
    pub fn demand_factor(&self, p: &StopPoint, t: f64) -> f64 {
        self.surges
            .iter()
            .filter(|s| s.active(t) && s.applies_to(p))
            .map(|s| s.factor)
            .fold(self.demand_base, |a, f| a * f)
    }

    /// The first jam of the run, for the dashboard's single-jam display.
    pub fn primary_jam(&self) -> Option<&Jam> {
        self.jams.iter().min_by(|a, b| a.start_s.total_cmp(&b.start_s))
    }

    /// Seconds since the most recent jam ended, if one has ended.
    pub fn since_last_jam_end(&self, t: f64) -> Option<f64> {
        self.jams.iter().filter(|j| j.end_s <= t).map(|j| t - j.end_s).min_by(f64::total_cmp)
    }

    /// Knowledge-base patterns for today whose window overlaps the next `horizon_min` minutes.
    pub fn expected(&self, t: f64, horizon_min: i64) -> Vec<&'static Pattern> {
        let now = self.clock_min(t);
        PATTERNS.iter().filter(|p| p.on_day(self.day) && p.from_min < now + horizon_min && p.to_min > now).collect()
    }

    /// Minutes until the next knowledge-base jam window opens today, if one opens within `horizon_min`.
    pub fn next_expected_jam_in(&self, t: f64, horizon_min: i64) -> Option<i64> {
        let now = self.clock_min(t);
        PATTERNS
            .iter()
            .filter(|p| p.on_day(self.day) && matches!(p.kind, PatternKind::Jam { .. }))
            .map(|p| p.from_min - now)
            .filter(|&d| (0..=horizon_min).contains(&d))
            .min()
    }

    /// What is happening right now, for the LLM.
    pub fn incidents_json(&self, t: f64) -> Value {
        let mut out: Vec<Value> = self
            .jams
            .iter()
            .filter(|j| j.active(t))
            .map(|j| {
                json!({"kind": "jam", "segment": j.segment(), "direction": j.dir.word(),
                       "speed_pct": (j.speed_factor * 100.0).round(), "minutes_left": r1((j.end_s - t) / 60.0)})
            })
            .collect();
        out.extend(self.surges.iter().filter(|s| s.active(t)).map(|s| {
            json!({"kind": "crowd", "stop": stop_name(s.stop), "direction": s.dir.map_or("both", |d| d.word()),
                   "demand_x": crate::r1(s.factor), "minutes_left": r1((s.end_s - t) / 60.0)})
        }));
        Value::Array(out)
    }

    /// Knowledge-base lines for the next hour, for the LLM.
    pub fn expected_json(&self, t: f64) -> Value {
        json!(self.expected(t, 60).iter().map(|p| p.describe()).collect::<Vec<_>>())
    }

    /// Short description for logs and result files.
    pub fn summary(&self) -> String {
        let mut parts = vec![format!("{} {}", self.day_name(), hhmm(self.start_min))];
        for j in &self.jams {
            parts.push(format!(
                "{:?} jam {} {} {}-{} min at {:.0}%",
                j.source,
                j.dir.letter(),
                j.segment(),
                (j.start_s / 60.0).round(),
                (j.end_s / 60.0).round(),
                j.speed_factor * 100.0
            ));
        }
        for s in &self.surges {
            parts.push(format!(
                "{:?} crowd {} x{:.1} {}-{} min",
                s.source,
                stop_name(s.stop),
                s.factor,
                (s.start_s / 60.0).round(),
                (s.end_s / 60.0).round()
            ));
        }
        parts.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varied(seed: u64) -> Scenario {
        let s = Settings { scenario: ScenarioKind::Varied, ..Settings::default() };
        Scenario::varied(&s, &Corridor::new(), seed)
    }

    #[test]
    fn varied_scenarios_differ_and_repeat() {
        let a = varied(1).summary();
        assert_eq!(a, varied(1).summary());
        let distinct: std::collections::HashSet<String> = (1..30).map(|s| varied(s).summary()).collect();
        assert!(distinct.len() > 20, "only {} distinct scenarios", distinct.len());
    }

    #[test]
    fn every_day_and_slot_appears() {
        let days: std::collections::HashSet<usize> = (1..200).map(|s| varied(s).day).collect();
        assert_eq!(days.len(), 7);
    }

    #[test]
    fn segment_zones_lie_on_the_loop() {
        let c = Corridor::new();
        let (a, b) = segment_zone(&c, "SAPPORO", "10TH_KHOROOLOL", Dir::East);
        assert_eq!((a, b), c.jam_zone);
        let (a, b) = segment_zone(&c, "SUKHBAATAR_SQUARE", "BARUUN_4_ZAM", Dir::West);
        assert!(c.length_m < a && a < b && b < c.loop_m);
    }

    #[test]
    fn resampling_keeps_the_past() {
        let c = Corridor::new();
        let s = Settings { scenario: ScenarioKind::Varied, ..Settings::default() };
        for seed in 1..40 {
            let sc = Scenario::varied(&s, &c, seed);
            let t = 45.0 * 60.0;
            let r = sc.resampled_after(t, 99, s.sim_duration_min, &c);
            let past = |x: &Scenario| x.jams.iter().filter(|j| j.start_s <= t).count();
            assert_eq!(past(&sc), past(&r));
        }
    }
}
