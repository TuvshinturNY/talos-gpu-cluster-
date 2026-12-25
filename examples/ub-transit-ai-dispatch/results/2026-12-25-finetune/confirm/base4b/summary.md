Lockstep evaluation: 40 seeds (221..260), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:4b-instruct-2507-q4_K_M

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 12.62 | 2.53 | 6206.06 | 0.43 | 0.61 | 1437.78 | 76 | 1.4 |
| C policy-v3 | 17.23 | 2.92 | 7156.26 | 0.53 | 1.26 | 1403.03 | 78 | 1.9 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +4.60 [+2.90, +6.56] * worse | +0.38 [+0.21, +0.58] * worse | +950.19 [+541.04, +1433.51] * worse | +0.10 [+0.07, +0.13] * worse | +0.66 [+0.50, +0.82] * worse | -34.75 [-49.45, -21.38] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 22.0 | 362/363 (100%) | 0 | 761 / 908 ms | 881 · 182 ms | 33 · 494 ms |
