Lockstep evaluation: 20 seeds (201..220), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:4b-instruct-2507-q4_K_M

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 11.22 | 2.42 | 4894.88 | 0.38 | 0.35 | 1277.55 | 66 | 1.1 |
| C policy-v3 | 12.69 | 2.52 | 5199.60 | 0.44 | 0.78 | 1266.20 | 72 | 1.9 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| C policy-v3 | +1.47 [+0.30, +2.85] * worse | +0.10 [-0.00, +0.22] | +304.72 [+40.52, +597.85] * worse | +0.06 [+0.03, +0.09] * worse | +0.44 [+0.23, +0.70] * worse | -11.35 [-27.75, +2.80] |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v3 | 16.0 | 104/104 (100%) | 0 | 741 / 903 ms | 863 · 181 ms | 33 · 495 ms |
