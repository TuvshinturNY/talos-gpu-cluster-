# Do the results hold when the simulation changes? (2026-12-27)

**Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.** The plan, written before the runs,
is [PROTOCOL.md](PROTOCOL.md). One assumption changes at a time; nothing was retrained or re-tuned. Seeds 301-340, 40 days
per case, each case run once. No model call failed.

## Findings

- **Against the untouched 1.7B:** the fine-tuned model lost fewer passenger-minutes in all five cases. With no spare buses
  its mean wait was worse.
- **Against the rules:** it lost fewer passenger-minutes in two cases (12 buses; no spare buses) and was too close to call
  in three. Peak wait was worse in four cases and too close to call in one. Mean wait was worse in all five.
- **Against the re-tuned rules, which use no AI:** it never clearly lost fewer passenger-minutes. The re-tuned rules were
  better with slower traffic and with more passengers.
- **With no spare buses,** always giving the same constant answer could not be told apart from the model on any measure.

These comparisons are not corrected for multiple testing, so a single result could be chance.

## Fine-tuned model against each other method

Difference [95% confidence interval], then days won-tied-lost. Bold: the interval excludes zero. For riders delivered, above
zero is better; for the rest, below zero.

### No change

| Compared with | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Untouched 1.7B | **−1,089 [−1,670, −640]** 38-0-2 | **−2.3 [−4.3, −0.6]** 20-9-11 | **−0.14 [−0.26, −0.03]** 26-0-14 | **+34 [+15, +56]** 32-0-8 |
| Rules | −64 [−284, +170] 27-0-13 | **+2.1 [+1.1, +3.1]** 6-9-25 | **+0.23 [+0.13, +0.33]** 11-0-29 | −4 [−16, +9] 15-3-22 |
| Re-tuned rules | +120 [−56, +298] 15-0-25 | **+1.2 [+0.2, +2.3]** 12-6-22 | +0.02 [−0.06, +0.10] 21-0-19 | −1 [−14, +11] 19-0-21 |
| Constant answer | **−818 [−1,292, −448]** 37-0-3 | **−1.9 [−3.1, −0.7]** 25-10-5 | **−0.36 [−0.50, −0.25]** 39-0-1 | **+24 [+7, +42]** 33-1-6 |

### Slower traffic (14.4 km/h, not 21.6)

| Compared with | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Untouched 1.7B | **−880 [−1,316, −502]** 32-2-6 | **−1.3 [−2.8, −0.1]** 17-11-12 | −0.11 [−0.24, 0.00] 22-2-16 | **+15 [+4, +26]** 26-2-12 |
| Rules | −202 [−509, +100] 26-2-12 | **+1.2 [+0.1, +2.5]** 8-13-19 | **+0.18 [+0.09, +0.29]** 13-2-25 | −8 [−18, +2] 19-2-19 |
| Re-tuned rules | **+296 [+26, +582]** 14-0-26 | +0.5 [−0.7, +1.9] 12-9-19 | −0.02 [−0.11, +0.06] 21-0-19 | −6 [−17, +3] 19-0-21 |
| Constant answer | **−516 [−807, −251]** 31-2-7 | **−1.7 [−3.0, −0.6]** 17-14-9 | **−0.34 [−0.44, −0.25]** 35-2-3 | **+11 [+4, +19]** 25-6-9 |

### 30% more passengers

| Compared with | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Untouched 1.7B | **−1,122 [−1,837, −493]** 36-0-4 | **−1.6 [−3.1, −0.2]** 22-7-11 | −0.12 [−0.28, +0.04] 25-0-15 | **+27 [+8, +50]** 27-1-12 |
| Rules | +302 [−100, +760] 19-0-21 | **+2.7 [+1.6, +3.9]** 2-12-26 | **+0.36 [+0.24, +0.49]** 6-0-34 | **−28 [−44, −12]** 13-2-25 |
| Re-tuned rules | **+394 [+6, +863]** 17-0-23 | +1.1 [−0.4, +2.6] 14-5-21 | +0.09 [−0.03, +0.23] 24-0-16 | **−16 [−31, −2]** 13-0-27 |
| Constant answer | **−951 [−1,662, −317]** 33-0-7 | −1.4 [−3.1, +0.2] 23-8-9 | **−0.35 [−0.53, −0.18]** 34-0-6 | **+29 [+10, +49]** 29-1-10 |

### 12 buses, not 16

| Compared with | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Untouched 1.7B | **−1,207 [−1,681, −802]** 35-0-5 | **−1.9 [−3.6, −0.4]** 20-5-15 | **−0.26 [−0.43, −0.11]** 31-0-9 | **+28 [+14, +45]** 27-1-12 |
| Rules | **−218 [−391, −45]** 24-0-16 | **+1.5 [+0.5, +2.5]** 11-9-20 | **+0.15 [+0.04, +0.26]** 14-0-26 | −4 [−13, +4] 16-0-24 |
| Re-tuned rules | +210 [−32, +435] 16-0-24 | +0.2 [−1.0, +1.4] 17-7-16 | +0.06 [−0.07, +0.18] 19-0-21 | +4 [−9, +18] 20-1-19 |
| Constant answer | **−919 [−1,330, −565]** 34-0-6 | **−3.0 [−4.4, −1.7]** 22-12-6 | **−0.51 [−0.69, −0.34]** 37-0-3 | **+34 [+20, +50]** 32-1-7 |

### No spare buses

| Compared with | Passenger-min lost | Peak wait (min) | Mean wait (min) | Riders delivered |
|---|---|---|---|---|
| Untouched 1.7B | **−274 [−486, −88]** 30-0-10 | +0.2 [−0.9, +1.2] 12-6-22 | **+0.14 [+0.05, +0.23]** 9-0-31 | +4 [−6, +15] 19-1-20 |
| Rules | **−296 [−524, −94]** 30-0-10 | +0.8 [−0.1, +1.6] 11-6-23 | **+0.21 [+0.12, +0.31]** 5-0-35 | −2 [−12, +8] 17-0-23 |
| Re-tuned rules | −111 [−237, +19] 26-0-14 | −0.2 [−0.8, +0.3] 13-16-11 | **−0.10 [−0.17, −0.03]** 32-0-8 | +1 [−7, +8] 23-1-16 |
| Constant answer | −32 [−152, +93] 12-15-13 | 0.0 [−0.5, +0.5] 5-27-8 | −0.03 [−0.10, +0.03] 17-15-8 | −3 [−10, +3] 10-17-13 |

## Files and versions

`<case>/cpu` holds the methods without a model, `ft` the fine-tuned model and `base17` the untouched 1.7B. The intervals in
each `summary.md` come from the simulator's own bootstrap and differ slightly from those above, which
[`analyze.py`](../../finetune/analyze.py) computes. Ignore the timings: other work ran on the PC.

| Item | sha256 |
|---|---|
| `PROTOCOL.md`, before the runs | `0e8b1be19c24d6e6dd5ef0a80dc95ac218b17dc38bf602ff1cd4d189dfe33236` |
| Program (`sim.exe`), with the new `TRAFFIC_KMH` and `DEMAND_SCALE` settings | `5f88839912a10a1b4e6cd8e7f2f188ab4f8f5b781a1aa03d2cd67aaf8db07380` |

With default settings this program first reproduced the published runs on seeds 201-220 exactly: rules, re-tuned rules,
constant answer and the fine-tuned model. Ollama was 0.40.26 here and 0.40.25 for the published runs.

## Run one case again

```powershell
$env:TRAFFIC_KMH = "16"; $env:LLM_MODEL = "dispatch-ft-v3"
cargo run --release -- eval --seeds 40 --first-seed 301 --variants b,policy-v3 --scenario varied --out results/my-run
```
