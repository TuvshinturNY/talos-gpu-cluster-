# Protocol, written 2026-12-27 before any run below

**Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.** Question: do the published
conclusions depend on the simulator's assumptions, or do they hold when those assumptions change?

- Frozen model `dispatch-ft-v3` (GGUF sha256 e42edfae96198880930dfb0e6bd1bc75e405258471321a5bd85d9689b4a341bd), untouched
  Qwen3-1.7B, rules B, re-tuned rules, constant answer. Nothing is retrained or re-tuned for any condition.
- Seeds 301-340: never run before this file was written. Every condition uses the same 40 seeds. Each is run once.
- Conditions, one change at a time, varied scenarios:

| Condition | Change | Why |
|---|---|---|
| baseline | none | repeats the published setting on fresh days |
| slow | `TRAFFIC_KMH=16` (14.4 km/h at -30 °C, was 21.6) | the simulator is known to be too fast in the centre; the city's page once showed 14.4 km/h there |
| busy | `DEMAND_SCALE=1.3` | 30% more passengers |
| fewer-buses | `FLEET_SIZE=12` | 12 buses, not 16 |
| no-spares | `STANDBY_BUSES=0` | removes the spare buses, which the model uses more than the rules |

- Measures: passenger-minutes lost (primary) and peak wait, then mean wait and riders delivered. Paired by seed,
  95% bootstrap interval, win/tie/loss.
- How it will be read, per condition: "better" or "worse" only if the interval excludes 0; otherwise "too close to
  call", never "equal". All conditions are reported, whatever they show. No correction for multiple comparisons.
- The judge is left out (slow, and not needed for the question). Time per decision is not measured: other work runs on
  the PC meanwhile.
- The program gained two settings (`TRAFFIC_KMH`, `DEMAND_SCALE`). With their defaults it must first reproduce the
  published runs on seeds 201-220 exactly, for the model-free methods and the fine-tuned model.
