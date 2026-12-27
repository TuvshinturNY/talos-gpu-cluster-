Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3-1.7b-base

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 13.35 | 2.55 | 5985.29 | 0.43 | 0.70 | 1380.45 | 73 | 1.4 |
| C policy-v3 | 17.73 | 2.91 | 7010.89 | 0.50 | 0.85 | 1342.70 | 73 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +4.38 [+2.67, +6.22] * worse | +0.36 [+0.24, +0.50] * worse | +1025.60 [+614.78, +1536.43] * worse | +0.06 [+0.04, +0.09] * worse | +0.15 [+0.05, +0.26] * worse | -37.75 [-56.92, -21.00] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 20.6 | 131/131 (100%) | 0 | 635 / 860 ms | 871 · 93 ms | 33 · 478 ms |
