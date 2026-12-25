Lockstep evaluation: 20 seeds (101..120), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:8b

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| A static | 20.32 | 3.88 | 7995.11 | 0.72 | 4.69 | 1444.80 | 0 | 0.0 |
| B rules | 14.00 | 2.63 | 6651.39 | 0.46 | 0.80 | 1510.10 | 71 | 1.8 |
| B tuned rules | 14.01 | 2.85 | 6511.59 | 0.57 | 1.42 | 1508.50 | 69 | 1.9 |
| K constant answer | 18.94 | 3.36 | 7661.89 | 0.61 | 1.21 | 1470.05 | 62 | 0.0 |
| C placebo | 17.45 | 2.95 | 7403.78 | 0.59 | 1.44 | 1485.50 | 84 | 2.0 |
| J judge (rollouts) | 13.82 | 2.55 | 5938.49 | 0.48 | 0.91 | 1522.70 | 67 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| A static | +6.32 [+4.94, +7.72] * worse | +1.24 [+1.01, +1.50] * worse | +1343.71 [+897.48, +1810.45] * worse | +0.25 [+0.22, +0.29] * worse | +3.90 [+3.39, +4.40] * worse | -65.30 [-85.90, -46.10] * worse |
| B tuned rules | +0.01 [-1.49, +1.24] | +0.22 [+0.09, +0.36] * worse | -139.81 [-426.95, +148.64] | +0.11 [+0.06, +0.14] * worse | +0.63 [+0.36, +0.91] * worse | -1.60 [-16.10, +15.45] |
| K constant answer | +4.94 [+3.55, +6.67] * worse | +0.72 [+0.47, +1.02] * worse | +1010.50 [+548.52, +1553.67] * worse | +0.14 [+0.11, +0.17] * worse | +0.41 [+0.23, +0.60] * worse | -40.05 [-58.75, -23.05] * worse |
| C placebo | +3.45 [+1.81, +5.50] * worse | +0.32 [+0.09, +0.61] * worse | +752.39 [+268.39, +1352.05] * worse | +0.13 [+0.09, +0.16] * worse | +0.64 [+0.45, +0.88] * worse | -24.60 [-41.30, -9.50] * worse |
| J judge (rollouts) | -0.18 [-1.66, +1.18] | -0.09 [-0.18, -0.00] * better | -712.90 [-1085.59, -389.18] * better | +0.01 [-0.02, +0.04] | +0.11 [-0.14, +0.33] | +12.60 [+1.05, +24.95] * better |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C placebo | 21.4 | n/a | 0 | 0 / 0 ms | 0 · 0 ms | 0 · 0 ms |

## Judge decisions (434 decisions; every option played to the end of the run against 8 redrawn futures)

| Measure | Value |
|---|---|
| mean gain of best option over defaults | 105.0 passenger-min |
| defaults within 1% of best | 29% |
| mean spread best to worst option | 360.9 passenger-min |
| best released a standby bus | 40 of 115 decisions where one was available |
| best used SHORT_TURN | 26 of 97 decisions where it was possible |
| best used EXPRESS | 19 of 126 decisions where it was possible |

Best settings, counts (hold target rows, max hold columns):

| hold \ max | 60 s | 90 s | 120 s | 180 s |
|---|---|---|---|---|
| 60% | 229 | 10 | 6 | 3 |
| 70% | 25 | 9 | 5 | 9 |
| 80% | 23 | 9 | 8 | 13 |
| 90% | 32 | 12 | 12 | 29 |

By regime:

| Regime | decisions | mean gain over defaults | best kept defaults |
|---|---|---|---|
| normal | 169 | 67.9 | 2% |
| jam | 150 | 136.5 | 2% |
| recovery | 115 | 118.3 | 3% |
