Lockstep evaluation: 10 seeds (1..10), 90 min each, fleet 16, jam 8-33 min, model qwen3:4b-instruct-2507-q4_K_M

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered | holds | standby |
|---|---|---|---|---|---|---|---|
| B rules | 25.84 | 3.98 | 0.79 | 3.04 | 1671.20 | 84 | 2.0 |
| C policy-v1 | 27.74 | 4.30 | 0.93 | 3.62 | 1590.10 | 103 | 2.0 |

Paired difference vs B rules (mean [95% bootstrap CI]; * = CI excludes 0):

| Variant | peak wait (min) | mean wait (min) | mean headway CV | mean bunched buses | riders delivered |
|---|---|---|---|---|---|
| C policy-v1 | +1.90 [+0.42, +3.74] * worse | +0.32 [+0.14, +0.53] * worse | +0.14 [+0.08, +0.21] * worse | +0.58 [+0.40, +0.77] * worse | -81.10 [-108.90, -51.80] * worse |

| Variant | interventions/run | actions accepted | failed calls | latency p50 / p95 | prompt tokens · ms p50 | output tokens · ms p50 |
|---|---|---|---|---|---|---|
| C policy-v1 | 28.0 | 20/20 (100%) | 0 | 1048 / 2029 ms | 897 · 213 ms | 53 · 760 ms |

## Decision diagnosis (280 policy decisions, each played out against 48 alternatives for 15 simulated minutes)

Cost = passenger-minutes lost over the horizon: waiting at stops plus riding on held buses (lower is better).

| Measure | Value |
|---|---|
| mean regret vs best alternative | 501.2 passenger-min |
| mean difference vs default settings (80%, 180 s, no standby) | +61.5 passenger-min |
| near-optimal (within 2% of best) | 5% |
| better than defaults | 31% |
| worse than defaults | 69% |
| defaults are near-optimal | 0% |

By regime the LLM chose:

| Regime | decisions | mean regret | mean vs defaults |
|---|---|---|---|
| jam | 78 | 73.9 | -139.5 |
| recovery | 202 | 666.2 | +139.1 |

Hold target: chosen (rows) vs best (columns), counts:

| chosen \ best | 60% | 70% | 80% | 90% |
|---|---|---|---|---|
| 60% | 55 | 8 | 5 | 10 |
| 70% | 0 | 0 | 0 | 0 |
| 80% | 0 | 0 | 0 | 0 |
| 90% | 193 | 5 | 1 | 3 |

Max hold: chosen mean 155 s vs best mean 62 s.
Standby: released when the best was to keep it 1 times; kept when the best was to release it 101 times.
