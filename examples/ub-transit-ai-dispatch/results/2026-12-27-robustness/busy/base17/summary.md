Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3-1.7b-base

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 14.22 | 2.66 | 8298.37 | 0.46 | 0.86 | 1777.80 | 74 | 1.6 |
| C policy-v3 | 18.55 | 3.13 | 9721.95 | 0.52 | 0.96 | 1722.72 | 73 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +4.33 [+2.89, +5.86] * worse | +0.47 [+0.32, +0.65] * worse | +1423.58 [+936.55, +2019.44] * worse | +0.06 [+0.04, +0.08] * worse | +0.11 [+0.03, +0.20] * worse | -55.08 [-76.10, -35.20] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 21.1 | 136/136 (100%) | 0 | 635 / 870 ms | 874 · 93 ms | 33 · 479 ms |
