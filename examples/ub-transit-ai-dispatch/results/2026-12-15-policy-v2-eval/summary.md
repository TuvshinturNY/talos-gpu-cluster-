Lockstep evaluation: 20 seeds (101..120), 90 min each, fleet 16, jam 8-33 min, model qwen3:4b-instruct-2507-q4_K_M

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|
| B rules | 25.77 | 3.94 | 0.82 | 3.05 | 1665.65 | 87 | 2.0 |
| B tuned rules | 25.68 | 4.15 | 0.88 | 3.72 | 1669.65 | 88 | 2.0 |
| C policy-v1 | 28.66 | 4.31 | 0.93 | 3.63 | 1583.80 | 109 | 2.0 |
| C policy-v2 | 33.84 | 5.08 | 1.13 | 4.33 | 1571.10 | 110 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|
| B tuned rules | -0.09 [-0.60, +0.43] | +0.20 [+0.13, +0.27] * worse | +0.06 [+0.05, +0.07] * worse | +0.67 [+0.49, +0.85] * worse | +4.00 [-8.75, +16.50] |
| C policy-v1 | +2.89 [+1.44, +4.46] * worse | +0.37 [+0.26, +0.48] * worse | +0.11 [+0.07, +0.15] * worse | +0.58 [+0.46, +0.72] * worse | -81.85 [-96.85, -64.70] * worse |
| C policy-v2 | +8.08 [+7.03, +9.19] * worse | +1.14 [+1.01, +1.27] * worse | +0.31 [+0.28, +0.34] * worse | +1.28 [+1.12, +1.44] * worse | -94.55 [-107.80, -81.65] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v1 | 28.0 | 40/40 (100%) | 0 | 1079 / 2143 ms | 898 · 206 ms | 54 · 765 ms |
| C policy-v2 | 28.0 | 40/40 (100%) | 0 | 879 / 1975 ms | 880 · 180 ms | 30 · 608 ms |
