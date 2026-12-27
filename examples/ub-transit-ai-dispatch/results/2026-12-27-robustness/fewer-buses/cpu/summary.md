Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 12, varied scenarios (day, time and incidents drawn per seed), model qwen3:8b

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 15.46 | 3.47 | 7696.57 | 0.37 | 0.22 | 1352.58 | 41 | 1.2 |
| B tuned rules | 16.71 | 3.56 | 7267.95 | 0.51 | 0.74 | 1344.62 | 47 | 2.0 |
| K constant answer | 19.89 | 4.12 | 8397.46 | 0.49 | 0.52 | 1314.45 | 39 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| B tuned rules | +1.24 [+0.29, +2.27] * worse | +0.09 [-0.02, +0.20] | -428.62 [-639.97, -223.99] * better | +0.13 [+0.12, +0.15] * worse | +0.52 [+0.35, +0.70] * worse | -7.95 [-20.32, +4.20] |
| K constant answer | +4.42 [+3.12, +5.74] * worse | +0.65 [+0.46, +0.85] * worse | +700.89 [+415.37, +1019.96] * worse | +0.12 [+0.09, +0.14] * worse | +0.30 [+0.19, +0.43] * worse | -38.12 [-54.30, -23.88] * worse |
