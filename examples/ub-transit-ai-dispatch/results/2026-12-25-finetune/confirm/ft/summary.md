Lockstep evaluation: 40 seeds (221..260), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v3

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 12.62 | 2.53 | 6206.06 | 0.43 | 0.61 | 1437.78 | 76 | 1.4 |
| C policy-v3 | 14.29 | 2.78 | 6089.21 | 0.55 | 1.13 | 1428.72 | 71 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +1.67 [+0.77, +2.60] * worse | +0.25 [+0.16, +0.36] * worse | -116.85 [-314.26, +87.67] | +0.12 [+0.09, +0.15] * worse | +0.52 [+0.37, +0.67] * worse | -9.05 [-16.23, -2.15] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 23.1 | 149/149 (100%) | 0 | 365 / 433 ms | 873 · 94 ms | 32 · 217 ms |
