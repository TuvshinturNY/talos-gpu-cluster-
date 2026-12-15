Lockstep evaluation: 20 seeds (1..20), 90 min each, fleet 16, jam 8-33 min, model qwen3:4b-instruct-2507-q4_K_M

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|
| A static | 33.23 | 5.65 | 1.08 | 6.25 | 1548.35 | 0 | 0.0 |
| B rules | 25.73 | 3.94 | 0.80 | 3.06 | 1662.70 | 85 | 2.0 |
| C actions-v1 | 31.72 | 4.73 | 1.00 | 4.58 | 1539.15 | 99 | 2.0 |
| C actions-v2 | 33.50 | 4.81 | 1.07 | 4.46 | 1529.10 | 109 | 2.0 |
| C policy-v1 | 28.60 | 4.38 | 0.94 | 3.67 | 1581.25 | 108 | 2.0 |
| C placebo | 33.58 | 4.95 | 1.11 | 4.43 | 1553.85 | 107 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|
| A static | +7.50 [+6.49, +8.54] * worse | +1.72 [+1.60, +1.84] * worse | +0.28 [+0.25, +0.31] * worse | +3.19 [+2.82, +3.61] * worse | -114.35 [-131.20, -99.25] * worse |
| C actions-v1 | +5.99 [+4.44, +7.50] * worse | +0.79 [+0.57, +1.03] * worse | +0.20 [+0.16, +0.24] * worse | +1.52 [+1.32, +1.74] * worse | -123.55 [-140.80, -105.10] * worse |
| C actions-v2 | +7.77 [+5.48, +9.86] * worse | +0.88 [+0.66, +1.10] * worse | +0.26 [+0.20, +0.32] * worse | +1.40 [+1.15, +1.64] * worse | -133.60 [-156.15, -110.15] * worse |
| C policy-v1 | +2.87 [+1.55, +4.22] * worse | +0.44 [+0.31, +0.57] * worse | +0.14 [+0.10, +0.19] * worse | +0.61 [+0.45, +0.78] * worse | -81.45 [-99.70, -63.30] * worse |
| C placebo | +7.84 [+6.85, +8.83] * worse | +1.02 [+0.90, +1.12] * worse | +0.31 [+0.28, +0.33] * worse | +1.37 [+1.08, +1.63] * worse | -108.85 [-122.00, -95.55] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | output tokens p50 |
|---|---|---|---|---|---|
| C actions-v1 | 28.0 | 491/1153 (43%) | 0 | 2190 / 2881 ms | 138 |
| C actions-v2 | 28.0 | 890/1113 (80%) | 0 | 1197 / 1470 ms | 50 |
| C policy-v1 | 28.0 | 40/40 (100%) | 0 | 1016 / 1175 ms | 54 |
| C placebo | 25.0 | n/a | 0 | 0 / 0 ms | 0 |
