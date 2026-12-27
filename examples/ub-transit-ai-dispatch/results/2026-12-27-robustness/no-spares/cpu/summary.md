Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:8b

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 16.52 | 2.89 | 7004.39 | 0.50 | 0.76 | 1351.78 | 76 | 0.0 |
| B tuned rules | 17.54 | 3.20 | 6819.52 | 0.60 | 1.21 | 1349.12 | 61 | 0.0 |
| K constant answer | 17.29 | 3.14 | 6739.81 | 0.57 | 1.13 | 1353.12 | 64 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| B tuned rules | +1.02 [+0.34, +1.66] * worse | +0.31 [+0.24, +0.37] * worse | -184.87 [-373.17, -20.53] * better | +0.10 [+0.09, +0.11] * worse | +0.44 [+0.33, +0.56] * worse | -2.65 [-11.35, +6.95] |
| K constant answer | +0.77 [+0.13, +1.37] * worse | +0.25 [+0.17, +0.31] * worse | -264.59 [-442.81, -109.19] * better | +0.07 [+0.06, +0.08] * worse | +0.37 [+0.26, +0.48] * worse | +1.35 [-6.92, +10.38] |
