Lockstep evaluation: 20 seeds (101..120), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v3

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 14.00 | 2.63 | 6651.39 | 0.46 | 0.80 | 1510.10 | 71 | 1.8 |
| C policy-v3 | 15.92 | 2.89 | 6707.69 | 0.58 | 1.28 | 1491.25 | 76 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +1.91 [+0.52, +3.22] * worse | +0.26 [+0.14, +0.39] * worse | +56.30 [-217.43, +358.89] | +0.11 [+0.07, +0.15] * worse | +0.48 [+0.25, +0.72] * worse | -18.85 [-32.15, -6.10] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 22.6 | 74/74 (100%) | 0 | 363 / 420 ms | 880 · 94 ms | 32 · 218 ms |
