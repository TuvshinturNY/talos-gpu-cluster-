Lockstep evaluation: 20 seeds (201..220), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:8b

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| A static | 14.01 | 3.23 | 5427.41 | 0.60 | 4.01 | 1250.80 | 0 | 0.0 |
| B rules | 11.22 | 2.42 | 4894.88 | 0.38 | 0.35 | 1277.55 | 66 | 1.1 |
| B tuned rules | 11.26 | 2.56 | 4670.08 | 0.48 | 0.82 | 1280.10 | 56 | 2.0 |
| K constant answer | 13.20 | 2.76 | 5186.04 | 0.46 | 0.62 | 1264.00 | 56 | 0.0 |
| C placebo | 12.16 | 2.47 | 5021.08 | 0.45 | 0.82 | 1270.00 | 73 | 1.9 |
| J judge (rollouts) | 10.44 | 2.38 | 4525.18 | 0.40 | 0.54 | 1294.15 | 63 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| A static | +2.78 [+1.93, +3.65] * worse | +0.81 [+0.68, +0.96] * worse | +532.53 [+348.55, +735.42] * worse | +0.22 [+0.20, +0.25] * worse | +3.66 [+3.33, +4.02] * worse | -26.75 [-39.80, -12.85] * worse |
| B tuned rules | +0.03 [-0.75, +0.84] | +0.14 [+0.06, +0.22] * worse | -224.79 [-369.65, -88.68] * better | +0.10 [+0.08, +0.12] * worse | +0.47 [+0.33, +0.62] * worse | +2.55 [-5.70, +11.80] |
| K constant answer | +1.97 [+1.09, +3.00] * worse | +0.34 [+0.21, +0.50] * worse | +291.16 [+79.21, +528.83] * worse | +0.08 [+0.05, +0.11] * worse | +0.27 [+0.13, +0.43] * worse | -13.55 [-23.70, -4.40] * worse |
| C placebo | +0.93 [-0.26, +2.38] | +0.05 [-0.04, +0.17] | +126.21 [-111.91, +389.70] | +0.07 [+0.04, +0.10] * worse | +0.47 [+0.28, +0.68] * worse | -7.55 [-26.10, +6.75] |
| J judge (rollouts) | -0.79 [-1.79, +0.23] | -0.04 [-0.11, +0.04] | -369.69 [-485.42, -261.45] * better | +0.02 [+0.01, +0.04] * worse | +0.19 [+0.06, +0.34] * worse | +16.60 [+7.35, +26.85] * better |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C placebo | 15.6 | n/a | 0 | 0 / 0 ms | 0 · 0 ms | 0 · 0 ms |

## Judge decisions (316 decisions; every option played to the end of the run against 8 redrawn futures)

| Measure | Value |
|---|---|
| mean gain of best option over defaults | 77.0 passenger-min |
| defaults within 1% of best | 28% |
| mean spread best to worst option | 249.1 passenger-min |
| best released a standby bus | 40 of 81 decisions where one was available |
| best used SHORT_TURN | 12 of 61 decisions where it was possible |
| best used EXPRESS | 10 of 76 decisions where it was possible |

Best settings, counts (hold target rows, max hold columns):

| hold \ max | 60 s | 90 s | 120 s | 180 s |
|---|---|---|---|---|
| 60% | 181 | 10 | 5 | 0 |
| 70% | 21 | 7 | 5 | 9 |
| 80% | 11 | 3 | 7 | 11 |
| 90% | 17 | 5 | 7 | 17 |

By regime:

| Regime | decisions | mean gain over defaults | best kept defaults |
|---|---|---|---|
| normal | 177 | 64.1 | 2% |
| jam | 78 | 110.7 | 1% |
| recovery | 61 | 71.3 | 8% |
