//! Peace Avenue (Enkhtaivan Avenue) corridor geometry.
//!
//! Coordinates are approximate and only set stop spacing. They are not survey data, and the
//! passenger rates are illustrative rush-hour values, not measurements from Ulaanbaatar's
//! bus operator.
//!
//! The route is a one-dimensional loop: eastbound from Tavan Shar to Officers' Palace
//! (0..L metres), then westbound back to Tavan Shar (L..2L). Each intermediate stop has one
//! platform ("stop point") per direction; the two terminals have one each.

use serde_json::{Value, json};

pub struct Stop {
    pub key: &'static str,
    pub name: &'static str,
    pub name_mn: &'static str,
    pub lat: f64,
    pub lon: f64,
    pub rate_east: f64,   // passengers per minute arriving at the eastbound platform
    pub rate_west: f64,   // passengers per minute arriving at the westbound platform
    pub alight_east: f64, // share of riders on an eastbound bus who get off here
    pub alight_west: f64, // share of riders on a westbound bus who get off here
}

/// West to east. Morning rush: residential west, jobs in the centre.
pub const STOPS: [Stop; 7] = [
    Stop {
        key: "TAVAN_SHAR",
        name: "Tavan Shar",
        name_mn: "Таван шар",
        lat: 47.9146,
        lon: 106.8602,
        rate_east: 4.0,
        rate_west: 0.0,
        alight_east: 0.0,
        alight_west: 1.0,
    },
    Stop {
        key: "SAPPORO",
        name: "Sapporo",
        name_mn: "Саппоро",
        lat: 47.9152,
        lon: 106.8770,
        rate_east: 3.5,
        rate_west: 0.8,
        alight_east: 0.08,
        alight_west: 0.35,
    },
    Stop {
        key: "10TH_KHOROOLOL",
        name: "10th Khoroolol",
        name_mn: "10-р хороолол",
        lat: 47.9158,
        lon: 106.8890,
        rate_east: 3.0,
        rate_west: 1.0,
        alight_east: 0.12,
        alight_west: 0.30,
    },
    Stop {
        key: "BARILGACHDIIN_TALBAI",
        name: "Barilgachdiin Talbai",
        name_mn: "Барилгачдын талбай",
        lat: 47.9167,
        lon: 106.9000,
        rate_east: 2.5,
        rate_west: 1.5,
        alight_east: 0.20,
        alight_west: 0.20,
    },
    Stop {
        key: "IKH_DELGUUR",
        name: "State Department Store",
        name_mn: "Их дэлгүүр",
        lat: 47.9166,
        lon: 106.9085,
        rate_east: 1.5,
        rate_west: 2.2,
        alight_east: 0.30,
        alight_west: 0.15,
    },
    Stop {
        key: "SUKHBAATAR_SQUARE",
        name: "Sukhbaatar Square",
        name_mn: "Сүхбаатарын талбай",
        lat: 47.9180,
        lon: 106.9172,
        rate_east: 1.0,
        rate_west: 2.8,
        alight_east: 0.35,
        alight_west: 0.10,
    },
    Stop {
        key: "OFFICERS_PALACE",
        name: "Officers' Palace",
        name_mn: "Офицеруудын ордон",
        lat: 47.9192,
        lon: 106.9420,
        rate_east: 0.0,
        rate_west: 2.0,
        alight_east: 1.0,
        alight_west: 0.0,
    },
];

/// The traffic-jam event: eastbound, between these two stops.
pub const JAM_FROM_STOP: &str = "SAPPORO";
pub const JAM_TO_STOP: &str = "10TH_KHOROOLOL";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    East,
    West,
}

impl Dir {
    pub fn word(self) -> &'static str {
        match self {
            Dir::East => "eastbound",
            Dir::West => "westbound",
        }
    }
    pub fn letter(self) -> &'static str {
        match self {
            Dir::East => "E",
            Dir::West => "W",
        }
    }
}

pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6_371_000.0;
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let (dp, dl) = (p2 - p1, (lon2 - lon1).to_radians());
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().asin()
}

pub struct StopPoint {
    pub index: usize,
    pub stop: usize, // index into STOPS
    pub dir: Dir,    // direction of buses that board here
    pub pos: f64,    // metres along the loop
    pub terminal: bool,
    pub rate_per_min: f64,
    pub alight_frac: f64,      // ignored at terminals, where everyone gets off
    pub mirror: Option<usize>, // same stop, opposite direction (None at terminals)
}

impl StopPoint {
    pub fn stop(&self) -> &'static Stop {
        &STOPS[self.stop]
    }
}

pub struct Corridor {
    pub stop_dist: Vec<f64>, // physical distance of each stop from Tavan Shar
    pub length_m: f64,       // one direction
    pub loop_m: f64,
    pub points: Vec<StopPoint>,
    pub jam_zone: (f64, f64),
}

impl Default for Corridor {
    fn default() -> Self {
        Self::new()
    }
}

impl Corridor {
    pub fn new() -> Self {
        let mut dist = vec![0.0];
        for w in STOPS.windows(2) {
            let d = dist.last().copied().unwrap_or(0.0) + haversine_m(w[0].lat, w[0].lon, w[1].lat, w[1].lon);
            dist.push(d);
        }
        let length_m = *dist.last().unwrap();
        let loop_m = 2.0 * length_m;
        let n = STOPS.len();

        // (stop, dir, pos, terminal, rate, alight)
        let mut raw: Vec<(usize, Dir, f64, bool, f64, f64)> = Vec::new();
        // Eastbound platforms: every stop except Officers' Palace, which starts the westbound leg.
        for (i, s) in STOPS.iter().enumerate().take(n - 1) {
            raw.push((i, Dir::East, dist[i], i == 0, s.rate_east, s.alight_east));
        }
        // Westbound platforms: Officers' Palace down to Sapporo. Tavan Shar is position 0 again.
        for i in (1..n).rev() {
            let s = &STOPS[i];
            raw.push((i, Dir::West, loop_m - dist[i], i == n - 1, s.rate_west, s.alight_west));
        }
        let points: Vec<StopPoint> = raw
            .iter()
            .enumerate()
            .map(|(idx, &(stop, dir, pos, terminal, rate, alight))| {
                let mirror = if terminal { None } else { raw.iter().position(|r| r.0 == stop && r.1 != dir) };
                StopPoint { index: idx, stop, dir, pos, terminal, rate_per_min: rate, alight_frac: alight, mirror }
            })
            .collect();

        let mut c = Corridor { stop_dist: dist, length_m, loop_m, points, jam_zone: (0.0, 0.0) };
        c.jam_zone = (c.point_for(JAM_FROM_STOP, Dir::East).pos, c.point_for(JAM_TO_STOP, Dir::East).pos);
        c
    }

    pub fn point_for(&self, key: &str, dir: Dir) -> &StopPoint {
        self.points.iter().find(|p| p.stop().key == key && p.dir == dir).expect("stop point exists")
    }

    /// The terminal stop point for a terminal key (TAVAN_SHAR or OFFICERS_PALACE).
    pub fn terminal(&self, key: &str) -> Option<&StopPoint> {
        self.points.iter().find(|p| p.terminal && p.stop().key == key)
    }

    pub fn terminals(&self) -> impl Iterator<Item = &StopPoint> {
        self.points.iter().filter(|p| p.terminal)
    }

    pub fn direction_at(&self, pos: f64) -> Dir {
        if pos < self.length_m { Dir::East } else { Dir::West }
    }

    /// Distance from Tavan Shar along the avenue, for drawing both directions on one axis.
    pub fn physical_m(&self, pos: f64) -> f64 {
        if pos <= self.length_m { pos } else { self.loop_m - pos }
    }

    pub fn in_jam_zone(&self, pos: f64) -> bool {
        self.jam_zone.0 <= pos && pos < self.jam_zone.1
    }

    pub fn to_json(&self) -> Value {
        json!({
            "length_m": crate::r1(self.length_m),
            "loop_m": crate::r1(self.loop_m),
            "stops": STOPS.iter().enumerate().map(|(i, s)| json!({
                "key": s.key, "name": s.name, "name_mn": s.name_mn, "lat": s.lat, "lon": s.lon,
                "d_m": crate::r1(self.stop_dist[i]),
            })).collect::<Vec<_>>(),
            "points": self.points.iter().map(|p| json!({
                "index": p.index, "key": p.stop().key, "direction": p.dir.letter(),
                "d_m": crate::r1(self.physical_m(p.pos)), "terminal": p.terminal,
            })).collect::<Vec<_>>(),
            "jam_zone_m": [crate::r1(self.jam_zone.0), crate::r1(self.jam_zone.1)],
        })
    }
}
