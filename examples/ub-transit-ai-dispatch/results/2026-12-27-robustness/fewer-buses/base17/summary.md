Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 12, varied scenarios (day, time and incidents drawn per seed), model qwen3-1.7b-base

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 15.46 | 3.47 | 7696.57 | 0.37 | 0.22 | 1352.58 | 41 | 1.2 |
| C policy-v3 | 18.85 | 3.87 | 8684.96 | 0.42 | 0.23 | 1320.12 | 39 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +3.38 [+2.07, +4.80] * worse | +0.41 [+0.26, +0.57] * worse | +988.39 [+645.64, +1366.58] * worse | +0.05 [+0.03, +0.07] * worse | +0.01 [-0.04, +0.06] | -32.45 [-46.23, -20.82] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 19.5 | 36/36 (100%) | 0 | 627 / 849 ms | 868 · 91 ms | 33 · 480 ms |
