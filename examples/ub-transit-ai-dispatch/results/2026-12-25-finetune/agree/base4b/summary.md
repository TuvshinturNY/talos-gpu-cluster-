Lockstep evaluation: 20 seeds (201..220), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:4b-instruct-2507-q4_K_M

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 11.22 | 2.42 | 4894.88 | 0.38 | 0.35 | 1277.55 | 66 | 1.1 |
| C policy-v3 | 12.44 | 2.50 | 5156.46 | 0.44 | 0.77 | 1269.55 | 72 | 1.9 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +1.21 [+0.19, +2.46] * worse | +0.08 [-0.01, +0.19] | +261.58 [+23.12, +532.54] * worse | +0.06 [+0.03, +0.09] * worse | +0.43 [+0.22, +0.69] * worse | -8.00 [-23.90, +5.65] |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 16.0 | 104/104 (100%) | 0 | 749 / 1615 ms | 863 · 181 ms | 33 · 490 ms |

## Decision diagnosis (320 policy decisions, each compared with every alternative, played out to the end of the run against 8 redrawn futures)

Cost = passenger-minutes lost from the decision to the end of the run: waiting at stops plus riding on held buses (lower is better). Each option runs 10 min, then mode B's rules.

| Measure | Value |
|---|---|
| mean regret vs best alternative | 126.7 passenger-min |
| mean difference vs default settings (80%, 180 s, no standby) | +3.7 passenger-min |
| near-optimal (within 2% of best) | 32% |
| better than defaults | 13% |
| worse than defaults | 17% |
| defaults are near-optimal | 34% |

By regime the LLM chose:

| Regime | decisions | mean regret | mean vs defaults |
|---|---|---|---|
| normal | 254 | 111.6 | +4.2 |
| jam | 66 | 184.6 | +2.1 |

Hold target: chosen (rows) vs best (columns), counts:

| chosen \ best | 60% | 70% | 80% | 90% |
|---|---|---|---|---|
| 60% | 0 | 0 | 0 | 0 |
| 70% | 0 | 0 | 0 | 0 |
| 80% | 183 | 27 | 38 | 72 |
| 90% | 0 | 0 | 0 | 0 |

Max hold: chosen mean 180 s vs best mean 73 s.
Standby: released when the best was to keep it 13 times; kept when the best was to release it 14 times.
