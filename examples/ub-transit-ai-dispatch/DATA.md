# Where the data comes from

**Everything measured in this demo is a simulated stress test. No live or cached Ulaanbaatar traffic, weather or
bus data is used, in the dashboard, in training or in evaluation.** The simulator's only outgoing calls go to
Ollama and its own PostgreSQL; the viewer's browser also loads OpenStreetMap map tiles.

| Input | Source | Real? |
|---|---|---|
| Road path (11.7 km), eight stop positions | OpenStreetMap, route computed once with OSRM | Real, stored in `route.rs` and `corridor.rs` |
| Passenger arrivals, alighting shares | Hand-written rates, drawn from the seed | Synthetic |
| Traffic jams, crowds, their usual days and hours (`scenario.rs`) | 11 hand-written patterns plus random incidents, drawn from the seed | Synthetic |
| Driving speed (24 km/h, about 21.6 at -30 °C) | Assumption | Synthetic |
| Temperature (-30 °C) and its effects | Constant assumption | Synthetic |
| Dispatcher playbook | 10 hand-written rules | Synthetic |
| Fine-tuning labels | The judge, playing options out inside this simulator | Synthetic |

A "seed" is one synthetic day: weekday, time slot, passengers, jams and crowds all follow from that number.

## Public Ulaanbaatar sources, checked 2026-12-25, not used

| Site | What it shows | Status here |
|---|---|---|
| [open.ulaanbaatar.mn/traffic](https://open.ulaanbaatar.mn/traffic) | Live corridor speeds, travel times, congestion notices, weather | Not connected. No documented public API or licence was found on the pages checked. |
| [imap.hamuga.mn](https://imap.hamuga.mn) | Map with public-transport routes and stops | Not connected. No documented public API or licence was found on the pages checked; live bus positions were not confirmed. |

Reusing either feed needs the operators' permission or published terms first.

## One plausibility check

Speeds shown on the city's page on Friday 2026-12-25 at about 09:17, read by hand once and used for nothing but this
comparison:

| Corridor | Shown average speed | Simulator, outside jams |
|---|---|---|
| Moscow Street, 5.2 km | 20.3 km/h | about 21.6 km/h between stops |
| Peace Avenue west, 3.0 km | 18.4 km/h | about 21.6 km/h between stops |
| Peace Avenue centre, 3.6 km | 14.4 km/h | about 21.6 km/h between stops |

The simulator is close in the west and too fast in the centre: the real avenue slows down there even without an
incident. One snapshot is not a calibration, and the two figures are not measured the same way (the city shows
general traffic; the simulator adds bus stops separately).
