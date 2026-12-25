# Can a small local LLM dispatch buses better than simple rules?

**Simulated stress test. Synthetic traffic and passengers on a real Ulaanbaatar road, not live city data.**

## Abstract

Bus bunching leaves riders waiting in the cold. Can a small language model on one 8 GB desktop GPU dispatch buses better than hand-written rules? An offline judge played every option to the end of each simulated day; Qwen3-1.7B was fine-tuned on its choices. On 20 unseen days the model beat its untouched version on passenger-minutes lost, −605 [−1,069, −280], 18–0–2, but could not be told apart from the rules, −121 [−316, +89], 13–0–7. On 40 confirmation days its peak wait was worse than the rules, +1.7 [+0.8, +2.6] minutes, 4–11–25. Nor could it be told apart from re-tuned rules on passenger-minutes lost. Fine-tuning improved the small model; it did not beat simple rules.

## Takeaways

1. **Fine-tuning worked, but simple rules are still the ones to beat.** The model beat both untouched models and a constant-answer control on total passenger time. It did not beat the rules, and on the confirmation days its peak wait was worse: +1.7 [+0.8, +2.6] minutes, 4–11–25.
2. **A judge shows what is possible before you train.** Offline search clearly beat the rules on passenger-minutes lost: −370 [−481, −259], 19–0–1. Its peak wait could not be told apart from the rules: −0.8 [−1.8, +0.2] minutes, 9–8–3. The model fell short of the judge.
3. **Learning the answer format makes a model faster.** 361 ms per decision against 607 ms for the same model untouched and 741 ms for the 4B (2.1× as long). The gap to the same-size model comes from no longer fighting the JSON constraint.

## Results

Difference [95% confidence interval], then days won–tied–lost. For waits and minutes lost, negative is better; for riders, positive is better.

### Headline test: 20 unseen days (seeds 201–220)

| Compared | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Fine-tuned 1.7B vs rules | −121 [−316, +89], 13–0–7 | 0.0 [−1.2, +1.2], 8–4–8 | +0.09 [−0.02, +0.21], 9–0–11 | +2 [−11, +14], 11–1–8 |
| Fine-tuned 1.7B vs untouched 1.7B | −605 [−1,069, −280], 18–0–2 | −1.6 [−3.4, −0.2], 10–4–6 | −0.09 [−0.18, −0.01], 15–0–5 | +20 [+10, +30], 16–1–3 |
| Fine-tuned 1.7B vs untouched 4B | −426 [−741, −165], 15–0–5 | −1.4 [−2.9, −0.2], 11–2–7 | −0.01 [−0.09, +0.07], 11–0–9 | +13 [+4, +23], 15–0–5 |
| Fine-tuned 1.7B vs constant answer | −412 [−717, −186], 18–0–2 | −1.9 [−3.1, −0.9], 12–7–1 | −0.25 [−0.35, −0.17], 20–0–0 | +15 [+9, +23], 18–0–2 |
| Fine-tuned 1.7B vs re-tuned rules | +103 [−64, +279], 8–0–12 | 0.0 [−1.0, +0.9], 11–2–7 | −0.05 [−0.14, +0.05], 13–0–7 | −1 [−12, +9], 10–0–10 |
| Fine-tuned 1.7B vs judge | +248 [+53, +451], 4–0–16 | +0.8 [−0.3, +1.8], 3–5–12 | +0.13 [+0.04, +0.23], 5–0–15 | −15 [−26, −6], 5–1–14 |
| Judge (offline) vs rules | −370 [−481, −259], 19–0–1 | −0.8 [−1.8, +0.2], 9–8–3 | −0.04 [−0.11, +0.04], 14–0–6 | +17 [+8, +26], 15–1–4 |

### Confirmation: 40 further unseen days (seeds 221–260), same frozen model, run once

| Compared | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Fine-tuned 1.7B vs rules | −117 [−315, +92], 29–0–11 | +1.7 [+0.8, +2.6], 4–11–25 | +0.25 [+0.16, +0.36], 5–0–35 | −9 [−16, −2], 11–2–27 |
| Fine-tuned 1.7B vs untouched 1.7B | −1,025 [−1,360, −717], 39–0–1 | −2.3 [−4.1, −0.8], 22–5–13 | −0.13 [−0.24, −0.04], 24–0–16 | +20 [+10, +31], 27–1–12 |
| Fine-tuned 1.7B vs untouched 4B | −1,067 [−1,584, −625], 36–0–4 | −2.9 [−5.3, −0.9], 18–5–17 | −0.13 [−0.33, +0.03], 16–0–24 | +26 [+11, +43], 26–1–13 |
| Fine-tuned 1.7B vs constant answer | −805 [−1,137, −509], 38–0–2 | −2.6 [−3.8, −1.5], 27–7–6 | −0.38 [−0.52, −0.26], 38–0–2 | +20 [+9, +32], 26–2–12 |
| Fine-tuned 1.7B vs re-tuned rules | −35 [−260, +197], 19–1–20 | +0.3 [−0.8, +1.5], 18–3–19 | −0.01 [−0.09, +0.09], 24–0–16 | +4 [−5, +13], 20–0–20 |
| Fine-tuned 1.7B vs judge | +552 [+365, +756], 4–0–36 | +1.3 [+0.3, +2.3], 10–7–23 | +0.27 [+0.19, +0.36], 2–0–38 | −16 [−25, −8], 9–1–30 |
| Judge (offline) vs rules | −669 [−891, −474], 38–0–2 | +0.4 [−0.3, +1.1], 11–8–21 | −0.02 [−0.09, +0.04], 23–0–17 | +7 [+1, +14], 24–3–13 |

### Agreement with the judge (headline test)

| Measure | Fine-tuned 1.7B | Always the usual answer |
|---|---|---|
| Exact same choice as the judge | 36% | 40% |

The model copies the judge's exact choice less often than a constant answer would. It gains by releasing standby buses, which the constant answer never does.
