Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.

Lockstep evaluation: 40 seeds (301..340), 90 min each, fleet 16, varied scenarios (day, time and incidents drawn per seed), model qwen3:8b

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|---|
| B rules | 17.02 | 3.63 | 8123.07 | 0.37 | 0.39 | 1206.33 | 46 | 0.9 |
| B tuned rules | 17.73 | 3.84 | 7624.55 | 0.46 | 1.15 | 1205.20 | 37 | 1.9 |
| K constant answer | 19.97 | 4.16 | 8437.07 | 0.46 | 0.79 | 1187.45 | 35 | 0.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | passenger-min lost | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|---|
| B tuned rules | +0.71 [+0.05, +1.34] * worse | +0.21 [+0.15, +0.27] * worse | -498.52 [-641.64, -354.86] * better | +0.09 [+0.08, +0.10] * worse | +0.75 [+0.62, +0.89] * worse | -1.12 [-9.88, +7.40] |
| K constant answer | +2.95 [+1.97, +3.93] * worse | +0.53 [+0.40, +0.66] * worse | +314.00 [+102.72, +539.82] * worse | +0.09 [+0.07, +0.11] * worse | +0.40 [+0.28, +0.52] * worse | -18.88 [-29.15, -9.07] * worse |
