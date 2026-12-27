Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3-1.7b-base

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 17.02 | 3.63 | 8123.07 | 0.37 | 0.39 | 1206.33 | 46 | 0.9 |
| C policy-v3 | 19.58 | 3.93 | 8800.41 | 0.40 | 0.41 | 1184.22 | 44 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +2.56 [+1.55, +3.71] * worse | +0.30 [+0.18, +0.43] * worse | +677.34 [+383.98, +1019.92] * worse | +0.03 [+0.02, +0.04] * worse | +0.02 [-0.04, +0.08] | -22.10 [-32.08, -13.32] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 18.5 | 71/71 (100%) | 0 | 630 / 854 ms | 872 · 92 ms | 33 · 482 ms |
