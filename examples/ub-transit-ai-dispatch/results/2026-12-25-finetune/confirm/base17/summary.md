Lockstep evaluation: 40 seeds (221..260), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3-1.7b-base

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 12.62 | 2.53 | 6206.06 | 0.43 | 0.61 | 1437.78 | 76 | 1.4 |
| C policy-v3 | 16.62 | 2.92 | 7114.18 | 0.49 | 0.65 | 1408.50 | 75 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +3.99 [+2.52, +5.64] * worse | +0.38 [+0.26, +0.52] * worse | +908.11 [+615.35, +1240.31] * worse | +0.06 [+0.04, +0.08] * worse | +0.04 [-0.06, +0.14] | -29.27 [-40.27, -19.15] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 21.2 | 119/119 (100%) | 0 | 629 / 729 ms | 872 · 92 ms | 33 · 482 ms |
