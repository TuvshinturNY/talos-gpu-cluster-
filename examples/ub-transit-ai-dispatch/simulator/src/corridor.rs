//! Peace Avenue (Энх тайвны өргөн чөлөө) corridor geometry, on the real road.
//!
//! Stop coordinates are OpenStreetMap bus stops snapped to the eastbound carriageway, and the
//! road path ([`ROUTE`]) is an OSRM driving route over OpenStreetMap data (© OpenStreetMap
//! contributors, ODbL). Distances along the corridor are measured along that path.
//! Passenger rates and alighting shares are illustrative rush-hour values, not measurements
//! from Ulaanbaatar's bus operator.
//!
//! The simulation treats the route as a one-dimensional loop: eastbound from Tavan Shar to
//! Officers' Palace (0..L metres), then westbound back (L..2L). Each intermediate stop has one
//! platform ("stop point") per direction; the two terminals have one each.

use serde_json::{Value, json};

pub use crate::route::ROUTE;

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

const fn stop(
    key: &'static str,
    name: &'static str,
    name_mn: &'static str,
    lat: f64,
    lon: f64,
    rates: (f64, f64),
    alight: (f64, f64),
) -> Stop {
    Stop {
        key,
        name,
        name_mn,
        lat,
        lon,
        rate_east: rates.0,
        rate_west: rates.1,
        alight_east: alight.0,
        alight_west: alight.1,
    }
}

/// West to east. Morning rush: homes in the west, jobs in the centre.
#[rustfmt::skip]
pub const STOPS: [Stop; 8] = [
    stop("TAVAN_SHAR",        "Tavan Shar",             "Таван шар",          47.90973, 106.81484, (3.5, 0.0), (0.00, 1.00)),
    stop("SAPPORO",           "Sapporo",                "Саппоро",            47.91260, 106.85231, (3.0, 0.6), (0.06, 0.30)),
    stop("10TH_KHOROOLOL",    "10th Khoroolol",         "10-р хороолол",      47.91364, 106.86748, (2.8, 0.8), (0.10, 0.25)),
    stop("BARUUN_4_ZAM",      "West Crossroads",        "Баруун 4 зам",       47.91518, 106.89525, (2.2, 1.2), (0.18, 0.20)),
    stop("IKH_DELGUUR",       "State Department Store", "Улсын их дэлгүүр",   47.91591, 106.90360, (1.4, 1.8), (0.25, 0.12)),
    stop("SUKHBAATAR_SQUARE", "Sukhbaatar Square",      "Сүхбаатарын талбай", 47.91679, 106.91782, (1.0, 2.4), (0.35, 0.08)),
    stop("ZUUN_4_ZAM",        "East Crossroads",        "Зүүн 4 зам",         47.91887, 106.94140, (0.8, 2.0), (0.30, 0.05)),
    stop("OFFICERS_PALACE",   "Officers' Palace",       "Офицеруудын ордон",  47.91585, 106.97022, (0.0, 1.6), (1.00, 0.00)),
];

/// The traffic-jam event: eastbound, between these two stops.
pub const JAM_FROM_STOP: &str = "SAPPORO";
pub const JAM_TO_STOP: &str = "10TH_KHOROOLOL";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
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

/// Cumulative distance in metres at every vertex of [`ROUTE`].
pub fn route_cumulative_m() -> Vec<f64> {
    let mut acc = vec![0.0];
    for w in ROUTE.windows(2) {
        let d = acc.last().copied().unwrap_or(0.0) + haversine_m(w[0].0, w[0].1, w[1].0, w[1].1);
        acc.push(d);
    }
    acc
}

/// Distance along the route of the vertex closest to (lat, lon).
fn distance_along_route(cum: &[f64], lat: f64, lon: f64) -> f64 {
    let (i, _) = ROUTE
        .iter()
        .enumerate()
        .map(|(i, p)| (i, haversine_m(p.0, p.1, lat, lon)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("route has points");
    cum[i]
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
    pub stop_dist: Vec<f64>, // distance of each stop from Tavan Shar along the road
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
        let cum = route_cumulative_m();
        let dist: Vec<f64> = STOPS.iter().map(|s| distance_along_route(&cum, s.lat, s.lon)).collect();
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

    /// Distance from Tavan Shar along the road, for drawing both directions on one path.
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
            "route": ROUTE.iter().map(|p| [p.0, p.1]).collect::<Vec<_>>(),
            "route_attribution": "© OpenStreetMap contributors (ODbL), route via OSRM",
        })
    }
}
