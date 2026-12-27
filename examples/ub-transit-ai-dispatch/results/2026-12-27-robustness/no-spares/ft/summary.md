Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v3

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 16.52 | 2.89 | 7004.39 | 0.50 | 0.76 | 1351.78 | 76 | 0.0 |
| C policy-v3 | 17.31 | 3.11 | 6708.17 | 0.55 | 0.93 | 1349.70 | 62 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +0.79 [-0.08, +1.59] | +0.21 [+0.11, +0.30] * worse | -296.22 [-528.93, -97.21] * better | +0.05 [+0.03, +0.06] * worse | +0.17 [+0.05, +0.29] * worse | -2.08 [-11.68, +8.78] |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 21.1 | 59/59 (100%) | 0 | 367 / 605 ms | 872 · 93 ms | 32 · 214 ms |
