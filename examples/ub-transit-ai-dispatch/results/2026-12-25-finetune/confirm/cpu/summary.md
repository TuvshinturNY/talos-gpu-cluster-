Lockstep evaluation: 40 seeds (221..260), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:8b

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| A static | 18.76 | 3.70 | 7281.34 | 0.70 | 4.52 | 1374.85 | 0 | 0.0 |
| B rules | 12.62 | 2.53 | 6206.06 | 0.43 | 0.61 | 1437.78 | 76 | 1.4 |
| B tuned rules | 13.96 | 2.79 | 6124.49 | 0.57 | 1.33 | 1425.10 | 71 | 2.0 |
| K constant answer | 16.87 | 3.16 | 6894.55 | 0.57 | 1.04 | 1408.85 | 63 | 0.0 |
| C placebo | 15.45 | 2.77 | 6722.54 | 0.56 | 1.30 | 1416.28 | 89 | 1.9 |
| J judge (rollouts) | 13.01 | 2.51 | 5537.45 | 0.47 | 0.81 | 1445.22 | 68 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| A static | +6.14 [+5.03, +7.27] * worse | +1.17 [+1.00, +1.36] * worse | +1075.28 [+754.72, +1446.56] * worse | +0.27 [+0.24, +0.30] * worse | +3.91 [+3.61, +4.23] * worse | -62.92 [-76.40, -50.55] * worse |
| B tuned rules | +1.35 [+0.66, +2.10] * worse | +0.26 [+0.19, +0.33] * worse | -81.58 [-232.18, +78.35] | +0.14 [+0.12, +0.16] * worse | +0.72 [+0.57, +0.88] * worse | -12.68 [-21.30, -4.47] * worse |
| K constant answer | +4.25 [+3.25, +5.29] * worse | +0.63 [+0.49, +0.79] * worse | +688.49 [+423.02, +1000.35] * worse | +0.14 [+0.11, +0.17] * worse | +0.43 [+0.29, +0.58] * worse | -28.93 [-39.20, -19.45] * worse |
| C placebo | +2.83 [+1.79, +3.95] * worse | +0.24 [+0.11, +0.41] * worse | +516.47 [+197.26, +902.49] * worse | +0.13 [+0.10, +0.16] * worse | +0.69 [+0.55, +0.83] * worse | -21.50 [-35.15, -10.25] * worse |
| J judge (rollouts) | +0.39 [-0.37, +1.14] | -0.02 [-0.09, +0.04] | -668.62 [-886.77, -475.46] * better | +0.03 [+0.01, +0.06] * worse | +0.20 [+0.06, +0.32] * worse | +7.45 [+0.70, +14.82] * better |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C placebo | 21.1 | n/a | 0 | 0 / 0 ms | 0 · 0 ms | 0 · 0 ms |

## Judge decisions (857 decisions; every option played to the end of the run against 8 redrawn futures)

| Measure | Value |
|---|---|
| mean gain of best option over defaults | 91.2 passenger-min |
| defaults within 1% of best | 35% |
| mean spread best to worst option | 352.5 passenger-min |
| best released a standby bus | 80 of 242 decisions where one was available |
| best used SHORT_TURN | 40 of 192 decisions where it was possible |
| best used EXPRESS | 34 of 241 decisions where it was possible |

Best settings, counts (hold target rows, max hold columns):

| hold \ max | 60 s | 90 s | 120 s | 180 s |
|---|---|---|---|---|
| 60% | 457 | 24 | 12 | 2 |
| 70% | 55 | 15 | 17 | 21 |
| 80% | 46 | 15 | 20 | 32 |
| 90% | 64 | 15 | 17 | 45 |

By regime:

| Regime | decisions | mean gain over defaults | best kept defaults |
|---|---|---|---|
| normal | 406 | 59.3 | 2% |
| jam | 275 | 141.7 | 1% |
| recovery | 176 | 85.8 | 7% |
