Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model dispatch-ft-v3

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 13.35 | 2.55 | 5985.29 | 0.43 | 0.70 | 1380.45 | 73 | 1.4 |
| C policy-v3 | 15.42 | 2.78 | 5921.63 | 0.56 | 1.19 | 1376.92 | 72 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +2.08 [+1.12, +3.11] * worse | +0.23 [+0.13, +0.33] * worse | -63.66 [-281.03, +170.64] | +0.12 [+0.09, +0.15] * worse | +0.49 [+0.32, +0.67] * worse | -3.52 [-16.00, +9.25] |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 21.5 | 139/139 (100%) | 0 | 375 / 669 ms | 874 · 96 ms | 32 · 217 ms |
