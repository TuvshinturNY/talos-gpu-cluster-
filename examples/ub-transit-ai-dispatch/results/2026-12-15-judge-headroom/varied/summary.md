Lockstep evaluation: 20 seeds (1..20), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), judge with 8 futures

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|
| A static | 17.70 | 3.45 | 0.66 | 3.98 | 1330.80 | 0 | 0.0 |
| B rules | 11.46 | 2.44 | 0.37 | 0.44 | 1381.90 | 65 | 1.1 |
| B tuned rules | 12.99 | 2.63 | 0.50 | 0.96 | 1375.35 | 60 | 2.0 |
| J judge (rollouts) | 11.86 | 2.40 | 0.42 | 0.65 | 1382.80 | 70 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|
| A static | +6.24 [+4.74, +7.79] * worse | +1.01 [+0.86, +1.18] * worse | +0.29 [+0.26, +0.32] * worse | +3.54 [+3.20, +3.86] * worse | -51.10 [-69.40, -33.95] * worse |
| B tuned rules | +1.53 [+0.69, +2.37] * worse | +0.20 [+0.13, +0.26] * worse | +0.13 [+0.11, +0.15] * worse | +0.53 [+0.38, +0.69] * worse | -6.55 [-13.35, +0.30] |
| J judge (rollouts) | +0.39 [-0.17, +1.01] | -0.03 [-0.10, +0.04] | +0.04 [+0.03, +0.06] * worse | +0.22 [+0.17, +0.26] * worse | +0.90 [-7.75, +8.30] |

## Judge decisions (340 decisions; every option played to the end of the run against 8 redrawn futures)

| Measure | Value |
|---|---|
| mean gain of best option over defaults | 76.9 passenger-min |
| defaults within 1% of best | 26% |
| mean spread best to worst option | 223.8 passenger-min |
| best released a standby bus | 40 of 102 decisions where one was available |

Best settings, counts (hold target rows, max hold columns):

| hold \ max | 60 s | 90 s | 120 s | 180 s |
|---|---|---|---|---|
| 60% | 95 | 12 | 5 | 10 |
| 70% | 20 | 2 | 7 | 13 |
| 80% | 15 | 5 | 4 | 25 |
| 90% | 47 | 10 | 12 | 58 |

By regime:

| Regime | decisions | mean gain over defaults | best kept defaults |
|---|---|---|---|
| normal | 189 | 61.6 | 4% |
| jam | 80 | 87.7 | 6% |
| recovery | 71 | 105.6 | 10% |
