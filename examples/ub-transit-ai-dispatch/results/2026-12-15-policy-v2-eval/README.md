# Decision diagnosis and policy-v2 (2026-12-15)

Why does the LLM's policy lose to the plain rules, and does fixing its choices help? This record covers three
experiments, in order:

1. **Diagnosis** ([`../2026-12-15-policy-diagnosis/`](../2026-12-15-policy-diagnosis/summary.md)): at every policy
   decision (280 decisions, seeds 1–10), each of the 48 possible settings was played out for 15 simulated minutes
   from the exact state the LLM saw.
2. **Policy-v2**: a compact answer (no free text) and a prompt rewritten from that diagnosis.
3. **Evaluation** (this folder): 20 fresh seeds (101–120, not used for the diagnosis), lockstep.

## 1. Diagnosis: where the LLM's choices went wrong

Cost = passenger-minutes lost over 15 minutes: waiting at stops plus riding on held buses. A first run counted
waiting only ([`../2026-12-15-policy-diagnosis-waiting-only/`](../2026-12-15-policy-diagnosis-waiting-only/summary.md));
that rewards holding, because a held bus evens out waits while delaying everyone on board, so it was replaced.

| Finding | Value |
|---|---|
| LLM choice worse than the default settings | 69% of decisions (+61.5 passenger-min on average) |
| LLM choice near the best of 48 | 5% |
| "Recovery" regime, 90% hold target, long holds | its costliest pattern (202 decisions, +139 vs defaults) |
| "Jam" regime, 60% hold target | a good choice (78 decisions, −139 vs defaults) |
| Standby bus kept when releasing was best | 101 times |
| Best settings over 15 minutes | 60% / 60 s in 239 of 280; release standby at once in 120 of 121 |

## 2. Policy-v2

* Output: `{"regime":…,"hold":…,"max":…,"standby":…,"mins":…}`, no free text: 30 tokens instead of 54.
* Prompt: the diagnosis findings as guidance (light holding, release standby buses early).

## 3. Evaluation (seeds 101–120)

| Mode | Peak wait (min) | Mean wait (min) | Mean headway CV | Riders delivered | Latency p50 / p95 | Output tokens p50 |
|---|---|---|---|---|---|---|
| **B rules** | **25.77** | **3.94** | **0.82** | 1,666 | – | – |
| B tuned (60%, max 60 s, standby into gaps > 1.2 headways) | 25.68 | 4.15 | 0.88 | 1,670 | – | – |
| C policy-v1 | 28.66 | 4.31 | 0.93 | 1,584 | 1.08 / 2.14 s | 54 |
| C policy-v2 | 33.84 | 5.08 | 1.13 | 1,571 | 0.88 / 1.98 s | 30 |

Paired difference against B (mean [95% CI]):

| Mode | Peak wait | Mean wait | Headway CV | Riders delivered |
|---|---|---|---|---|
| B tuned | −0.09 [−0.60, +0.43] | +0.20 [+0.13, +0.27] worse | +0.06 [+0.05, +0.07] worse | +4 [−9, +17] |
| C policy-v1 | +2.89 [+1.44, +4.46] worse | +0.37 [+0.26, +0.48] worse | +0.11 [+0.07, +0.15] worse | −82 [−97, −65] worse |
| C policy-v2 | +8.08 [+7.03, +9.19] worse | +1.14 [+1.01, +1.27] worse | +0.31 [+0.28, +0.34] worse | −95 [−108, −82] worse |

LLM timing (Ollama's own split, median): v1 reads 898 prompt tokens in 206 ms and writes 54 tokens in 765 ms;
v2 reads 880 tokens in 180 ms and writes 30 tokens in 608 ms.

## Conclusions

1. **Faster: yes.** Removing free text cut output from 54 to 30 tokens and median latency from 1.08 to 0.88 s.
   Writing tokens, not reading the prompt, is where the time goes (about 0.2 s to read 900 tokens).
2. **Better: no, and the reason is the diagnosis, not the model.** The 15-minute horizon is short-sighted. Light
   holding looks cheap over 15 minutes, but it lets bunches build up that cost more later. The rule re-tuned with the
   same settings is no better than B (mean wait worse), and the LLM told to follow them did much worse.
3. **The lesson for fine-tuning:** labels from a short-horizon judge would teach a small model exactly the wrong
   thing. Oracle labels must score the whole remaining run (or use reinforcement learning on full runs).
4. **In this scenario there is little for an LLM to decide.** The designed rule B remains the best controller, and
   every LLM variant so far is worse. This is consistent with the literature: LLMs add value where situations differ
   and context matters, not in one fixed, repeated scenario.

## Next steps

* **Full-horizon oracle:** score each candidate over the rest of the run, not 15 minutes, and re-check which
  settings really help in each regime.
* **Scenario variety:** day-of-week and time-of-day traffic patterns, random jam location, timing and severity,
  demand surges and breakdowns, with the typical patterns in the knowledge base. Situations then differ, which gives
  the LLM something to anticipate that a fixed rule cannot.
* **Small-model fine-tuning** on full-horizon oracle labels from many varied scenarios (QLoRA on Qwen3-1.7B or 4B),
  for decisions that are both faster and better.

## Files

* `summary.md`, `runs.json`: this evaluation.
* `../2026-12-15-policy-diagnosis/`: diagnosis summary, per-run diagnoses, and `oracle.jsonl` (280 states with the
  best 15-minute setting; superseded as training data by the full-horizon oracle).
