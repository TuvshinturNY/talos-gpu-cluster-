Lockstep evaluation: 20 seeds (201..220), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v3

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 11.22 | 2.42 | 4894.88 | 0.38 | 0.35 | 1277.55 | 66 | 1.1 |
| C policy-v3 | 11.25 | 2.51 | 4773.55 | 0.45 | 0.74 | 1279.30 | 65 | 1.9 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +0.02 [-1.17, +1.31] | +0.09 [-0.02, +0.21] | -121.32 [-321.57, +86.29] | +0.06 [+0.02, +0.11] * worse | +0.39 [+0.16, +0.67] * worse | +1.75 [-10.90, +13.45] |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 16.2 | 54/54 (100%) | 0 | 375 / 594 ms | 867 · 94 ms | 32 · 224 ms |

## Decision diagnosis (325 policy decisions, each compared with every alternative, played out to the end of the run against 8 redrawn futures)

Cost = passenger-minutes lost from the decision to the end of the run: waiting at stops plus riding on held buses (lower is better). Each option runs 10 min, then mode B's rules.

| Measure | Value |
|---|---|
| mean regret vs best alternative | 85.6 passenger-min |
| mean difference vs default settings (80%, 180 s, no standby) | -20.7 passenger-min |
| near-optimal (within 2% of best) | 53% |
| better than defaults | 57% |
| worse than defaults | 41% |
| defaults are near-optimal | 32% |

By regime the LLM chose:

| Regime | decisions | mean regret | mean vs defaults |
|---|---|---|---|
| normal | 130 | 87.0 | +1.1 |
| jam | 78 | 103.3 | -56.6 |
| recovery | 117 | 72.1 | -21.0 |

Hold target: chosen (rows) vs best (columns), counts:

| chosen \ best | 60% | 70% | 80% | 90% |
|---|---|---|---|---|
| 60% | 168 | 35 | 33 | 54 |
| 70% | 0 | 0 | 0 | 0 |
| 80% | 0 | 0 | 0 | 0 |
| 90% | 22 | 5 | 5 | 3 |

Max hold: chosen mean 73 s vs best mean 80 s.
Standby: released when the best was to keep it 10 times; kept when the best was to release it 30 times.
