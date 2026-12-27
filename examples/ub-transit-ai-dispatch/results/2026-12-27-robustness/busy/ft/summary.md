Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v3

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 14.22 | 2.66 | 8298.37 | 0.46 | 0.86 | 1777.80 | 74 | 1.6 |
| C policy-v3 | 16.93 | 3.01 | 8600.20 | 0.59 | 1.65 | 1750.10 | 74 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +2.70 [+1.64, +3.95] * worse | +0.36 [+0.24, +0.49] * worse | +301.83 [-101.11, +767.65] | +0.13 [+0.10, +0.16] * worse | +0.80 [+0.64, +0.96] * worse | -27.70 [-43.95, -12.43] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 21.9 | 172/172 (100%) | 0 | 376 / 645 ms | 888 · 95 ms | 32 · 215 ms |
