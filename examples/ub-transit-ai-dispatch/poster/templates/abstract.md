# Can a small local LLM dispatch buses better than simple rules?

**Simulated stress test. Synthetic traffic and passengers on a real Ulaanbaatar road, not live city data.**

## Abstract

Bus bunching leaves riders waiting in the cold. Can a small language model on one 8 GB desktop GPU dispatch buses better than hand-written rules? An offline judge played every option to the end of each simulated day; Qwen3-1.7B was fine-tuned on its choices. On 20 unseen days the model beat its untouched version on passenger-minutes lost, {{ci:test:ft:base17:lost}}, {{wtl:test:ft:base17:lost}}, but could not be told apart from the rules, {{ci:test:ft:rules:lost}}, {{wtl:test:ft:rules:lost}}. On 40 confirmation days its peak wait was worse than the rules, {{ci:confirmation:ft:rules:peak}} minutes, {{wtl:confirmation:ft:rules:peak}}. Nor could it be told apart from re-tuned rules on passenger-minutes lost. Fine-tuning improved the small model; it did not beat simple rules.

## Takeaways

1. **Fine-tuning worked, but simple rules are still the ones to beat.** The model beat both untouched models and a constant-answer control on total passenger time. It did not beat the rules, and on the confirmation days its peak wait was worse: {{ci:confirmation:ft:rules:peak}} minutes, {{wtl:confirmation:ft:rules:peak}}.
2. **A judge shows what is possible before you train.** Offline search clearly beat the rules on passenger-minutes lost: {{ci:test:judge:rules:lost}}, {{wtl:test:judge:rules:lost}}. Its peak wait could not be told apart from the rules: {{ci:test:judge:rules:peak}} minutes, {{wtl:test:judge:rules:peak}}. The model fell short of the judge.
3. **Learning the answer format makes a model faster.** {{ms:ft}} ms per decision against {{ms:base17}} ms for the same model untouched and {{ms:base4b}} ms for the 4B ({{ratio:base4b:ft}}× as long). The gap to the same-size model comes from no longer fighting the JSON constraint.

## Results

Difference [95% confidence interval], then days won–tied–lost. For waits and minutes lost, negative is better; for riders, positive is better.

### Headline test: 20 unseen days (seeds 201–220)

| Compared | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Fine-tuned 1.7B vs rules | {{ci:test:ft:rules:lost}}, {{wtl:test:ft:rules:lost}} | {{ci:test:ft:rules:peak}}, {{wtl:test:ft:rules:peak}} | {{ci:test:ft:rules:mean}}, {{wtl:test:ft:rules:mean}} | {{ci:test:ft:rules:riders}}, {{wtl:test:ft:rules:riders}} |
| Fine-tuned 1.7B vs untouched 1.7B | {{ci:test:ft:base17:lost}}, {{wtl:test:ft:base17:lost}} | {{ci:test:ft:base17:peak}}, {{wtl:test:ft:base17:peak}} | {{ci:test:ft:base17:mean}}, {{wtl:test:ft:base17:mean}} | {{ci:test:ft:base17:riders}}, {{wtl:test:ft:base17:riders}} |
| Fine-tuned 1.7B vs untouched 4B | {{ci:test:ft:base4b:lost}}, {{wtl:test:ft:base4b:lost}} | {{ci:test:ft:base4b:peak}}, {{wtl:test:ft:base4b:peak}} | {{ci:test:ft:base4b:mean}}, {{wtl:test:ft:base4b:mean}} | {{ci:test:ft:base4b:riders}}, {{wtl:test:ft:base4b:riders}} |
| Fine-tuned 1.7B vs constant answer | {{ci:test:ft:constant:lost}}, {{wtl:test:ft:constant:lost}} | {{ci:test:ft:constant:peak}}, {{wtl:test:ft:constant:peak}} | {{ci:test:ft:constant:mean}}, {{wtl:test:ft:constant:mean}} | {{ci:test:ft:constant:riders}}, {{wtl:test:ft:constant:riders}} |
| Fine-tuned 1.7B vs re-tuned rules | {{ci:test:ft:tuned:lost}}, {{wtl:test:ft:tuned:lost}} | {{ci:test:ft:tuned:peak}}, {{wtl:test:ft:tuned:peak}} | {{ci:test:ft:tuned:mean}}, {{wtl:test:ft:tuned:mean}} | {{ci:test:ft:tuned:riders}}, {{wtl:test:ft:tuned:riders}} |
| Fine-tuned 1.7B vs judge | {{ci:test:ft:judge:lost}}, {{wtl:test:ft:judge:lost}} | {{ci:test:ft:judge:peak}}, {{wtl:test:ft:judge:peak}} | {{ci:test:ft:judge:mean}}, {{wtl:test:ft:judge:mean}} | {{ci:test:ft:judge:riders}}, {{wtl:test:ft:judge:riders}} |
| Judge (offline) vs rules | {{ci:test:judge:rules:lost}}, {{wtl:test:judge:rules:lost}} | {{ci:test:judge:rules:peak}}, {{wtl:test:judge:rules:peak}} | {{ci:test:judge:rules:mean}}, {{wtl:test:judge:rules:mean}} | {{ci:test:judge:rules:riders}}, {{wtl:test:judge:rules:riders}} |

### Confirmation: 40 further unseen days (seeds 221–260), same frozen model, run once

| Compared | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Fine-tuned 1.7B vs rules | {{ci:confirmation:ft:rules:lost}}, {{wtl:confirmation:ft:rules:lost}} | {{ci:confirmation:ft:rules:peak}}, {{wtl:confirmation:ft:rules:peak}} | {{ci:confirmation:ft:rules:mean}}, {{wtl:confirmation:ft:rules:mean}} | {{ci:confirmation:ft:rules:riders}}, {{wtl:confirmation:ft:rules:riders}} |
| Fine-tuned 1.7B vs untouched 1.7B | {{ci:confirmation:ft:base17:lost}}, {{wtl:confirmation:ft:base17:lost}} | {{ci:confirmation:ft:base17:peak}}, {{wtl:confirmation:ft:base17:peak}} | {{ci:confirmation:ft:base17:mean}}, {{wtl:confirmation:ft:base17:mean}} | {{ci:confirmation:ft:base17:riders}}, {{wtl:confirmation:ft:base17:riders}} |
| Fine-tuned 1.7B vs untouched 4B | {{ci:confirmation:ft:base4b:lost}}, {{wtl:confirmation:ft:base4b:lost}} | {{ci:confirmation:ft:base4b:peak}}, {{wtl:confirmation:ft:base4b:peak}} | {{ci:confirmation:ft:base4b:mean}}, {{wtl:confirmation:ft:base4b:mean}} | {{ci:confirmation:ft:base4b:riders}}, {{wtl:confirmation:ft:base4b:riders}} |
| Fine-tuned 1.7B vs constant answer | {{ci:confirmation:ft:constant:lost}}, {{wtl:confirmation:ft:constant:lost}} | {{ci:confirmation:ft:constant:peak}}, {{wtl:confirmation:ft:constant:peak}} | {{ci:confirmation:ft:constant:mean}}, {{wtl:confirmation:ft:constant:mean}} | {{ci:confirmation:ft:constant:riders}}, {{wtl:confirmation:ft:constant:riders}} |
| Fine-tuned 1.7B vs re-tuned rules | {{ci:confirmation:ft:tuned:lost}}, {{wtl:confirmation:ft:tuned:lost}} | {{ci:confirmation:ft:tuned:peak}}, {{wtl:confirmation:ft:tuned:peak}} | {{ci:confirmation:ft:tuned:mean}}, {{wtl:confirmation:ft:tuned:mean}} | {{ci:confirmation:ft:tuned:riders}}, {{wtl:confirmation:ft:tuned:riders}} |
| Fine-tuned 1.7B vs judge | {{ci:confirmation:ft:judge:lost}}, {{wtl:confirmation:ft:judge:lost}} | {{ci:confirmation:ft:judge:peak}}, {{wtl:confirmation:ft:judge:peak}} | {{ci:confirmation:ft:judge:mean}}, {{wtl:confirmation:ft:judge:mean}} | {{ci:confirmation:ft:judge:riders}}, {{wtl:confirmation:ft:judge:riders}} |
| Judge (offline) vs rules | {{ci:confirmation:judge:rules:lost}}, {{wtl:confirmation:judge:rules:lost}} | {{ci:confirmation:judge:rules:peak}}, {{wtl:confirmation:judge:rules:peak}} | {{ci:confirmation:judge:rules:mean}}, {{wtl:confirmation:judge:rules:mean}} | {{ci:confirmation:judge:rules:riders}}, {{wtl:confirmation:judge:rules:riders}} |

### Agreement with the judge (headline test)

| Measure | Fine-tuned 1.7B | Always the usual answer |
|---|---|---|
| Exact same choice as the judge | {{pct:ft:exact_match}} | {{pct:ft:constant_answer_exact_match}} |

The model copies the judge's exact choice less often than a constant answer would. It gains by releasing standby buses, which the constant answer never does.
