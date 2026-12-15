# LLM v2 evaluation: 20 seeds, lockstep (2026-12-15)

The first matched-seed comparison of all dispatch modes, run with `ub-transit-sim eval`. Every mode saw the same 20
seeds (passenger arrivals and bus speed noise). The simulation paused while the LLM answered (lockstep), so the
results measure decision quality, not GPU speed.

## Setup

| Part | Spec |
|---|---|
| Simulator | commit after `f47711b` (LLM v2), `cargo run --release -- eval --seeds 20 --first-seed 1 --variants a,b,actions-v1,actions,policy,placebo` |
| Scenario | real 11.7 km route, 16 buses + 2 standby, −30 °C, 90 simulated minutes, eastbound jam Sapporo → 10th Khoroolol from minute 8 to 33 at 15% speed |
| LLM | `qwen3:4b-instruct-2507-q4_K_M` (digest `0edcdef34593`), Ollama 0.40.22, RTX 2070 SUPER 8 GB, `temperature 0`, thinking off |
| Retrieval | in-memory keyword search over the 10 playbook rules (no database in evaluation runs) |
| Statistics | paired differences against mode B per seed; 95% bootstrap confidence intervals (4,000 resamples) |

The modes:

| Mode | What the LLM does |
|---|---|
| A static | no control |
| B rules | no LLM: forward-headway holding (80% of target, max 180 s) and a standby rule |
| C actions-v1 | baseline v1: per-bus actions, static schema, original prompt, called on any anomaly |
| C actions-v2 | per-bus actions with a schema built per request (only buses in service, required fields per action, standby only while one is left, at most 2 actions), v2 prompt with budgets, anomaly must persist two checks |
| C policy-v1 | sets the rule's hold target and maximum hold for a regime (normal / jam / recovery) with a validity window, and may release a standby bus; the rule keeps sole authority over holds |
| C placebo | same moments and option lists as policy, random choices, no LLM |

## Results

| Mode | Peak wait (min) | Mean wait (min) | Mean headway CV | Mean bunched buses | Riders delivered | Holds |
|---|---|---|---|---|---|---|
| A static | 33.23 | 5.65 | 1.08 | 6.25 | 1,548 | 0 |
| **B rules** | **25.73** | **3.94** | **0.80** | **3.06** | **1,663** | 85 |
| C actions-v1 | 31.72 | 4.73 | 1.00 | 4.58 | 1,539 | 99 |
| C actions-v2 | 33.50 | 4.81 | 1.07 | 4.46 | 1,529 | 109 |
| C policy-v1 | 28.60 | 4.38 | 0.94 | 3.67 | 1,581 | 108 |
| C placebo | 33.58 | 4.95 | 1.11 | 4.43 | 1,554 | 107 |

Paired difference against B (mean [95% CI]); every C mode is significantly worse than B on every metric:

| Mode | Peak wait | Mean wait | Headway CV | Riders delivered |
|---|---|---|---|---|
| C actions-v1 | +5.99 [+4.44, +7.50] | +0.79 [+0.57, +1.03] | +0.20 [+0.16, +0.24] | −124 [−141, −105] |
| C actions-v2 | +7.77 [+5.48, +9.86] | +0.88 [+0.66, +1.10] | +0.26 [+0.20, +0.32] | −134 [−156, −110] |
| C policy-v1 | +2.87 [+1.55, +4.22] | +0.44 [+0.31, +0.57] | +0.14 [+0.10, +0.19] | −81 [−100, −63] |
| C placebo | +7.84 [+6.85, +8.83] | +1.02 [+0.90, +1.12] | +0.31 [+0.28, +0.33] | −109 [−122, −96] |

LLM behaviour:

| Mode | Calls per run | Actions accepted by the safety check | Failed calls | Latency p50 / p95 | Output tokens p50 |
|---|---|---|---|---|---|
| C actions-v1 | 28 | 491 / 1,153 (43%) | 0 | 2.19 / 2.88 s | 138 |
| C actions-v2 | 28 | 890 / 1,113 (80%) | 0 | 1.20 / 1.47 s | 50 |
| C policy-v1 | 28 | 40 / 40 (100%) | 0 | 1.02 / 1.18 s | 54 |

## What this shows

1. **v2 fixed what it set out to fix.** Actions passing the safety check rose from 43% to 80% (per-bus) and 100%
   (policy); empty ids and impossible standby requests can no longer be generated. Latency halved (2.2 s → 1.0–1.2 s)
   and output shrank from 138 to about 50 tokens.
2. **Valid is not the same as good.** With more actions accepted, per-bus v2 did *worse* than v1 (peak wait +1.8 min).
   Its extra accepted actions are mostly holds (109 per run), stacked on the rule's own. This matches the literature:
   an LLM issuing per-bus holds alongside a competent headway controller adds noise, not control.
3. **The policy role is clearly the better role.** Policy-v1 is the best LLM mode on every metric, and it beats the
   random placebo in 16 of 20 seeds (peak wait 28.6 vs 33.6 min), so its choices carry real judgment.
4. **But no LLM mode beats the plain rules** (policy beats B in 0 of 20 seeds). The most likely cause is the prompt,
   not the model: the policy prompt tells it to *lower* the hold target and maximum hold during a jam, a human
   hypothesis never tested against the simulator. If the model followed it, holding less during the jam would let
   the bunch form. This is not verified yet: the evaluation does not log which settings were chosen (next step).

## Next steps

* **Test the guidance before giving it to the model:** a headless grid search over fixed (hold target, maximum hold)
  pairs per regime, without any LLM, to find which settings actually help during a jam and during recovery. If no
  setting beats the defaults, the policy channel cannot add value and the honest result is "rules win".
* **Policy-v2 prompt** built from that grid-search evidence, and a "keep defaults" option as the recommended choice
  in normal service.
* **Model comparison** (Qwen3.5-4B, Qwen3-8B Q4_K_M) only after the prompt is grounded in evidence; a larger model
  following wrong guidance more faithfully would not help.
* Log the chosen policy settings per decision in `runs.json`, and record the reasons for the 20% of per-bus v2 actions the safety check still rejects (state-dependent checks such
  as over-full buses and the short-turn limit), which the evaluation does not log yet.

## Files

* `summary.md`: the tables as printed by the evaluation.
* `runs.json`: per-run metrics for all 120 runs (latencies and token counts per call included).
