# How much can any policy setter gain over the rules? (2026-12-15)

> **Superseded in part.** This run predates the short-turn and express moves and the 1% tie-break. With them the judge
> does beat the rules on total passenger time; see [`poster/abstract.md`](../../poster/abstract.md). Kept as the record of
> why the decision space was widened.

Before fine-tuning a small model on "best decision" labels, this run asks whether there is anything to
learn. A **judge** takes the LLM's place as policy setter. It is asked at the same moments, with the same
options (hold target, maximum hold, standby release). Instead of guessing, it plays every option out to the
**end of the run** against 8 redrawn futures and applies the best one. No LLM is involved.

That makes the judge a practical upper bound for this kind of controller: a model trained to imitate it can
at best match it.

## What changed in the simulator

- **Scenarios** (`src/scenario.rs`, `SCENARIO=varied` or `eval --scenario varied`):
  - Each seed draws a day of the week and a time slot: weekday 07:30, 12:00 or 17:30; weekend 11:00 or 17:30.
  - Recurring patterns from a synthetic day/time knowledge base happen with their probability, for example
    "Monday 07:40–08:40: eastbound jam Sapporo → 10th Khoroolol (85% of days)" or "weekend 11:00–14:00:
    crowds at the State Department Store".
  - Random incidents nobody can predict are added: a jam on any segment (50% of runs) and a crowd at any
    stop (30% of runs).
  - `classic` keeps the original Monday-morning demo.
- **LLM telemetry:** now includes `day`, `incidents_now` and `usual_next_hour` (the knowledge-base lines).
  New triggers fire for crowds and for a usual jam window opening within 15 minutes.
- **`policy-v3` prompt:** the compact v2 answer without v2's evidence, which came from the biased 15-minute
  judge. It tells the model to prepare for what usually happens next.
- **Full-run judge** (`eval.rs`: `judge`, `rollout_full`):
  - Each option runs for 10 minutes, then mode B's rules run to the end of the run.
  - Cost = passenger-minutes waiting at stops plus riding on held buses, to the end of the run.
  - Anything random that has not happened yet (arrivals, driving noise, scenario events not yet started) is
    redrawn for each future, so the judge cannot use knowledge of the future.
  - Options run in parallel on all CPU cores; a 90-minute run takes about 3 s.
- **`eval --variants judge`:** runs the judge as a controller and writes `labels.jsonl` (every option's cost
  per decision) and `train.jsonl` (chat-format fine-tuning data for `policy-v3`). These datasets (≈6 MB) are
  not committed; the commands below regenerate them.

## Results (20 seeds each, paired against rule mode B)

| Scenario | Judge vs B: peak wait | mean wait | riders delivered |
|---|---|---|---|
| varied | +0.39 min [−0.17, +1.01] | −0.03 min [−0.10, +0.04] | +0.9 [−7.8, +8.3] |
| classic | −0.15 min [−0.30, +0.00] | −0.04 min [−0.09, +0.01] | **+38.6 [+26.9, +50.3]** |

Full tables: [varied/summary.md](varied/summary.md), [classic/summary.md](classic/summary.md).

Variations tried on the varied scenarios, all within noise of B:
- 4 or 12 futures instead of 8;
- an extra weight of 5 per minute for riders waiting over 15 minutes.

## What it means

- **There is almost nothing to gain inside this decision space.** The best option at each decision looks
  much better than the defaults (77–229 passenger-minutes in the judge's own estimate). Over a whole run
  the effect is a tie with B on waits, plus 2% more riders delivered in the classic scenario. Most of a
  run's cost comes from the jam and the fleet size, which hold settings cannot change.
- **The earlier LLM results fit this.** Policy-v1 was 2.9 min worse than B on peak wait because its choices
  were bad (69% worse than the defaults). It was never competing for a large gain.
- **Fine-tuning on these labels can at best tie B on waits.** It could still fix the LLM's bad decisions
  (from clearly worse than the rules to as good as the best possible policy) at about 30 output tokens.
  It cannot show an LLM beating good rules.
- To show foresight paying off, the LLM needs decisions where knowing the day and hour changes the right
  answer before the rules can see anything. Examples: placing standby buses before a usual jam, short-turns
  into a gap, holding at a terminal to space buses ahead of a known crowd. Re-run the judge on that larger
  decision space first, and fine-tune only if it shows headroom.

## Reproduce

```powershell
$env:JUDGE_FUTURES = "8"
cargo run --release -- eval --seeds 20 --variants a,b,b-tuned,judge --scenario varied --out ..\results\2026-12-15-judge-headroom\varied
cargo run --release -- eval --seeds 20 --variants b,judge --scenario classic --out ..\results\2026-12-15-judge-headroom\classic
```

Patterns, rates and incidents are synthetic, not data from Ulaanbaatar's traffic authority or bus operator.
