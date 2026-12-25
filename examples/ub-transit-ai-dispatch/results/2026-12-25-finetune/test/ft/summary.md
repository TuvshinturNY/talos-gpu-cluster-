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
| C policy-v3 | 16.2 | 54/54 (100%) | 0 | 361 / 402 ms | 867 · 93 ms | 32 · 218 ms |
