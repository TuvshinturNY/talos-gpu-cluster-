Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:8b

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 13.35 | 2.55 | 5985.29 | 0.43 | 0.70 | 1380.45 | 73 | 1.4 |
| B tuned rules | 14.23 | 2.76 | 5801.27 | 0.56 | 1.29 | 1377.58 | 68 | 1.9 |
| K constant answer | 17.29 | 3.14 | 6739.81 | 0.57 | 1.13 | 1353.12 | 64 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| B tuned rules | +0.88 [+0.03, +1.73] * worse | +0.21 [+0.13, +0.29] * worse | -184.01 [-371.86, +20.10] | +0.12 [+0.11, +0.14] * worse | +0.58 [+0.46, +0.72] * worse | -2.88 [-13.30, +7.22] |
| K constant answer | +3.94 [+2.79, +5.07] * worse | +0.59 [+0.44, +0.75] * worse | +754.52 [+429.23, +1166.59] * worse | +0.14 [+0.11, +0.17] * worse | +0.43 [+0.30, +0.58] * worse | -27.32 [-42.90, -13.90] * worse |
