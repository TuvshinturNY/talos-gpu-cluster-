Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:8b

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 14.22 | 2.66 | 8298.37 | 0.46 | 0.86 | 1777.80 | 74 | 1.6 |
| B tuned rules | 15.86 | 2.92 | 8206.02 | 0.60 | 1.83 | 1765.75 | 74 | 2.0 |
| K constant answer | 18.33 | 3.37 | 9551.55 | 0.60 | 1.49 | 1721.42 | 65 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| B tuned rules | +1.64 [+0.68, +2.71] * worse | +0.26 [+0.18, +0.35] * worse | -92.35 [-382.44, +186.69] | +0.14 [+0.12, +0.16] * worse | +0.98 [+0.82, +1.14] * worse | -12.05 [-26.40, +2.10] |
| K constant answer | +4.11 [+2.76, +5.51] * worse | +0.71 [+0.53, +0.91] * worse | +1253.17 [+772.34, +1827.77] * worse | +0.14 [+0.11, +0.16] * worse | +0.64 [+0.50, +0.78] * worse | -56.38 [-77.92, -36.20] * worse |
