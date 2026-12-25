Lockstep evaluation: 20 seeds (201..220), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3-1.7b-base

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 11.22 | 2.42 | 4894.88 | 0.38 | 0.35 | 1277.55 | 66 | 1.1 |
| C policy-v3 | 12.85 | 2.60 | 5378.43 | 0.41 | 0.40 | 1259.80 | 67 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +1.62 [+0.38, +3.22] * worse | +0.18 [+0.07, +0.31] * worse | +483.55 [+173.99, +873.73] * worse | +0.03 [+0.01, +0.05] * worse | +0.05 [+0.00, +0.12] * worse | -17.75 [-34.85, -5.40] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 15.2 | 24/24 (100%) | 0 | 645 / 868 ms | 863 · 91 ms | 33 · 501 ms |

## Decision diagnosis (305 policy decisions, each compared with every alternative, played out to the end of the run against 8 redrawn futures)

Cost = passenger-minutes lost from the decision to the end of the run: waiting at stops plus riding on held buses (lower is better). Each option runs 10 min, then mode B's rules.

| Measure | Value |
|---|---|
| mean regret vs best alternative | 247.0 passenger-min |
| mean difference vs default settings (80%, 180 s, no standby) | +0.7 passenger-min |
| near-optimal (within 2% of best) | 12% |
| better than defaults | 3% |
| worse than defaults | 4% |
| defaults are near-optimal | 13% |

By regime the LLM chose:

| Regime | decisions | mean regret | mean vs defaults |
|---|---|---|---|
| normal | 6 | 129.9 | +0.0 |
| jam | 299 | 249.4 | +0.7 |

Hold target: chosen (rows) vs best (columns), counts:

| chosen \ best | 60% | 70% | 80% | 90% |
|---|---|---|---|---|
| 60% | 0 | 0 | 0 | 0 |
| 70% | 0 | 0 | 0 | 0 |
| 80% | 175 | 27 | 50 | 53 |
| 90% | 0 | 0 | 0 | 0 |

Max hold: chosen mean 180 s vs best mean 80 s.
Standby: released when the best was to keep it 0 times; kept when the best was to release it 250 times.
