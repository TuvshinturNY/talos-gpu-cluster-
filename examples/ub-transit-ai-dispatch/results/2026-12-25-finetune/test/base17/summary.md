Lockstep evaluation: 20 seeds (201..220), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3-1.7b-base

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 11.22 | 2.42 | 4894.88 | 0.38 | 0.35 | 1277.55 | 66 | 1.1 |
| C policy-v3 | 12.85 | 2.60 | 5378.43 | 0.41 | 0.40 | 1259.80 | 67 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +1.62 [+0.38, +3.22] * worse | +0.18 [+0.07, +0.31] * worse | +483.55 [+173.99, +873.73] * worse | +0.03 [+0.01, +0.05] * worse | +0.05 [+0.00, +0.12] * worse | -17.75 [-34.85, -5.40] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 15.2 | 24/24 (100%) | 0 | 607 / 682 ms | 863 · 87 ms | 33 · 472 ms |
