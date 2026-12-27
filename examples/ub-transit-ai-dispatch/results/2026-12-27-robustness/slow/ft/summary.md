Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v3

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 17.02 | 3.63 | 8123.07 | 0.37 | 0.39 | 1206.33 | 46 | 0.9 |
| C policy-v3 | 18.25 | 3.82 | 7920.88 | 0.46 | 0.99 | 1198.75 | 42 | 1.9 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +1.23 [+0.11, +2.45] * worse | +0.18 [+0.09, +0.29] * worse | -202.19 [-507.31, +90.76] | +0.09 [+0.07, +0.11] * worse | +0.60 [+0.42, +0.78] * worse | -7.58 [-17.62, +1.48] |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 20.4 | 137/137 (100%) | 0 | 373 / 627 ms | 877 · 94 ms | 32 · 216 ms |
