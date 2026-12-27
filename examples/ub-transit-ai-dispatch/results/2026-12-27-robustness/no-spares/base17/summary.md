Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3-1.7b-base

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 16.52 | 2.89 | 7004.39 | 0.50 | 0.76 | 1351.78 | 76 | 0.0 |
| C policy-v3 | 17.10 | 2.97 | 6981.72 | 0.50 | 0.82 | 1345.45 | 73 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +0.58 [-0.05, +1.41] | +0.07 [+0.03, +0.13] * worse | -22.68 [-107.58, +44.63] | -0.00 [-0.01, -0.00] * better | +0.06 [+0.02, +0.11] * worse | -6.33 [-11.57, -1.93] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 20.6 | 103/103 (100%) | 0 | 634 / 862 ms | 870 · 92 ms | 33 · 478 ms |
