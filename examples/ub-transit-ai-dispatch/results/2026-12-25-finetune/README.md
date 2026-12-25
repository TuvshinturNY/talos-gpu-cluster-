# Fine-tuned Qwen3-1.7B against the rules (2026-12-25)

**Simulated stress test, not live Ulaanbaatar data.** Findings and tables: [`poster/abstract.md`](../../poster/abstract.md).

| Folder or file | What it holds |
|---|---|
| `PROTOCOL.md` | The plan, written before the runs, with dated amendments |
| `dev/` | Seeds 101-120: `ft-v2` (all labels, lost clearly) and `ft-v3` (standby/move decisions, chosen) |
| `test/` | Seeds 201-220, the headline test |
| `confirm/` | Seeds 221-260, the confirmation set |
| `agree/` | The headline runs repeated with `--diagnose`, for agreement with the judge. Ignore their timings: other programs were using the GPU |
| `format_timing.*` | Writing speed with and without the JSON schema |
| `train-v2.txt`, `train-v3.txt` | Training accuracy checks |
| `hashes.txt` | SHA-256 of the program, labels and models |

`cpu/` holds the methods without a model (static, rules, re-tuned rules, constant answer, placebo, judge), `ft` the
fine-tuned model, `base17` and `base4b` the untouched ones.
