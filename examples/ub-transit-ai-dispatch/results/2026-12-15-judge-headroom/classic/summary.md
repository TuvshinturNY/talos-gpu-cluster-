Lockstep evaluation: 20 seeds (1..20), 90 min each, fleet 16, classic scenario (jam 8-33 min), judge with 8 futures

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|
| B rules | 25.73 | 3.94 | 0.80 | 3.06 | 1662.70 | 85 | 2.0 |
| J judge (rollouts) | 25.58 | 3.90 | 0.79 | 3.00 | 1701.30 | 84 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|
| J judge (rollouts) | -0.15 [-0.30, +0.00] | -0.04 [-0.09, +0.01] | -0.01 [-0.02, +0.00] | -0.06 [-0.17, +0.06] | +38.60 [+26.90, +50.25] * better |

## Judge decisions (600 decisions; every option played to the end of the run against 8 redrawn futures)

| Measure | Value |
|---|---|
| mean gain of best option over defaults | 229.1 passenger-min |
| defaults within 1% of best | 34% |
| mean spread best to worst option | 1357.1 passenger-min |
| best released a standby bus | 40 of 327 decisions where one was available |

Best settings, counts (hold target rows, max hold columns):

| hold \ max | 60 s | 90 s | 120 s | 180 s |
|---|---|---|---|---|
| 60% | 206 | 6 | 5 | 31 |
| 70% | 40 | 5 | 3 | 18 |
| 80% | 64 | 8 | 7 | 48 |
| 90% | 103 | 17 | 14 | 25 |

By regime:

| Regime | decisions | mean gain over defaults | best kept defaults |
|---|---|---|---|
| normal | 300 | 188.3 | 4% |
| jam | 180 | 156.0 | 1% |
| recovery | 120 | 441.0 | 16% |
