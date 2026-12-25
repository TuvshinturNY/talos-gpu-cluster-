Lockstep evaluation: 20 seeds (101..120), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v2

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 14.00 | 2.63 | 6651.39 | 0.46 | 0.80 | 1510.10 | 71 | 1.8 |
| C policy-v3 | 18.32 | 3.25 | 7413.55 | 0.61 | 1.28 | 1479.05 | 66 | 0.8 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +4.32 [+2.86, +6.18] * worse | +0.62 [+0.38, +0.91] * worse | +762.16 [+327.99, +1312.71] * worse | +0.15 [+0.12, +0.17] * worse | +0.48 [+0.29, +0.68] * worse | -31.05 [-47.80, -15.05] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 23.3 | 16/16 (100%) | 0 | 358 / 418 ms | 878 · 94 ms | 31 · 216 ms |
