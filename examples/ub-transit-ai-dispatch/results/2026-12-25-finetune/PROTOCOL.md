# Protocol, written 2026-12-25 before any run below

- Training labels: seeds 1001-1300, varied scenarios, judge with 8 futures and 1% tie-break.
- Development seeds: 101-120. Already used on 2026-12-16 (first fine-tune, tie-break check), so NOT unseen.
  Any choice between model versions is made here.
- Test seeds: 201-220. Never run before this file was written. Run once, with the model chosen above.
  Results are reported whatever they are.
- Compared with rules B, paired by seed: peak wait, mean wait, passenger-minutes lost (the judge's own cost),
  riders delivered. 95% bootstrap CI. Win/tie/loss per seed vs B and vs the judge.
- Primary metric: passenger-minutes lost. Claim "better than rules" only if its CI excludes 0.
  Claim "matches rules" never from a non-significant difference alone; report the interval.
- Controls: untouched Qwen3-1.7B (same GGUF q8_0, same prompt), Qwen3-4B, constant answer, placebo.
- Agreement with the judge: exact match on hold/max/standby/move, share of choices within 1% of the
  cheapest option, compared with the constant answer.
- Latency: measured with nothing else using CPU or GPU.

## Amendment, 2026-12-25 09:57 UST, before any development or test run

- Seeds 201-220 stay the headline test.
- Seeds 221-260 are a confirmation set: run once, with the same frozen model, reported beside the headline
  whatever they show.
- If the retrained model loses to the rules on development seeds 101-120 (mean passenger-minutes lost higher
  than rules B), try at most ONE fallback from the 2026-12-16 task list (4B with QLoRA; 2 epochs; more seeds;
  or training only on standby/move decisions). Choose between the two models on development seeds only, by
  passenger-minutes lost, then freeze.
- Labels are done: 5,633 decisions. Control "constant answer" = hold 60%, max 60 s, no standby, no move, the
  most common label (46.6%).
- Always report peak wait, difference, 95% CI and win/tie/loss. If the model loses to the rules or to the
  constant answer, the headline says so.
- Latency for the fine-tuned 1.7B, untouched 1.7B and 4B comes from runs with nothing else using CPU or GPU.

## Development result and the one fallback, 2026-12-25 11:46 UST, test seeds still unrun

- Retrained model ("v2") on seeds 101-120: +762 [+336, +1311] passenger-minutes vs rules. It loses, so the one
  allowed fallback applies.
- Cause: it released 0.8 standby buses per run (judge 2.0, rules 1.75). Standby releases and moves are 19% of the
  labels, so greedy decoding falls back to the majority answer. In the labels, a constant answer loses 248
  passenger-minutes where the judge acted and 49 elsewhere.
- Fallback ("v3"): train only on standby/move decisions. Definition: keep the 3,099 decisions where a standby bus or
  a move was available; repeat the 1,064 where the judge used one twice, so acting and not acting are about equally
  common. Everything else is unchanged (model, prompt, 1 epoch, learning rate, seed, q8_0).
- v2 or v3 is then chosen on seeds 101-120 by passenger-minutes lost, and frozen. No further training.

## Model frozen, 2026-12-25 13:15 UST, test and confirmation seeds still unrun

- Seeds 101-120, passenger-minutes lost vs rules: v2 +762 [+336, +1311]; v3 +56 [-233, +352]. v3 is chosen.
- Frozen: Ollama model dispatch-ft-v3, GGUF sha256 e42edfae96198880930dfb0e6bd1bc75e405258471321a5bd85d9689b4a341bd.
