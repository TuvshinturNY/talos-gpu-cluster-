Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 12, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v3

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 15.46 | 3.47 | 7696.57 | 0.37 | 0.22 | 1352.58 | 41 | 1.2 |
| C policy-v3 | 16.92 | 3.61 | 7478.08 | 0.49 | 0.59 | 1348.20 | 47 | 1.9 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +1.46 [+0.48, +2.43] * worse | +0.15 [+0.04, +0.26] * worse | -218.49 [-398.16, -44.20] * better | +0.11 [+0.09, +0.14] * worse | +0.37 [+0.27, +0.48] * worse | -4.38 [-13.10, +3.70] |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 20.6 | 111/111 (100%) | 0 | 371 / 651 ms | 869 · 93 ms | 32 · 215 ms |
