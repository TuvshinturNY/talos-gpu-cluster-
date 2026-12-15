Lockstep evaluation: 10 seeds (1..10), 90 min each, fleet 16, jam 8-33 min, model qwen3:4b-instruct-2507-q4_K_M

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|
| B rules | 25.84 | 3.98 | 0.79 | 3.04 | 1671.20 | 84 | 2.0 |
| C policy-v1 | 28.38 | 4.36 | 0.94 | 3.62 | 1582.40 | 104 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|
| C policy-v1 | +2.54 [+0.74, +4.74] * worse | +0.38 [+0.22, +0.54] * worse | +0.15 [+0.09, +0.21] * worse | +0.58 [+0.38, +0.74] * worse | -88.80 [-112.30, -66.00] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v1 | 28.0 | 20/20 (100%) | 0 | 1083 / 2123 ms | 898 · 207 ms | 54 · 767 ms |

## Decision diagnosis (280 policy decisions, each played out against 48 alternatives for 15 simulated minutes)

Cost = passenger-minutes of waiting over the horizon (lower is better).

| Measure | Value |
|---|---|
| mean regret vs best alternative | 119.5 passenger-min |
| mean difference vs default settings (80%, 180 s, no standby) | -20.2 passenger-min |
| near-optimal (within 2% of best) | 16% |
| better than defaults | 58% |
| worse than defaults | 41% |
| defaults are near-optimal | 9% |

By regime the LLM chose:

| Regime | decisions | mean regret | mean vs defaults |
|---|---|---|---|
| jam | 75 | 92.4 | +10.4 |
| recovery | 205 | 129.4 | -31.4 |

Hold target: chosen (rows) vs best (columns), counts:

| chosen \ best | 60% | 70% | 80% | 90% |
|---|---|---|---|---|
| 60% | 0 | 2 | 4 | 69 |
| 70% | 0 | 0 | 0 | 0 |
| 80% | 0 | 0 | 0 | 0 |
| 90% | 16 | 8 | 17 | 164 |

Max hold: chosen mean 156 s vs best mean 89 s.
Standby: released when the best was to keep it 1 times; kept when the best was to release it 102 times.
