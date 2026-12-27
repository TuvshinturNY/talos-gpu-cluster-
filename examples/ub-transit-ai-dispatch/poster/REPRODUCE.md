# Reproduce

**Simulated stress test: synthetic traffic and passengers, not live Ulaanbaatar data.** Inputs are listed in
[DATA.md](../DATA.md); the plan written before the runs is
[PROTOCOL.md](../results/2026-12-25-finetune/PROTOCOL.md).

## Code

| Item | Value |
|---|---|
| Commit | `693b8daf04ac3ae20afae54e079e9c2dcf5b7e67` (built on `300bb05`, which does not contain this work) |
| Git tree of `simulator/` | `798c306f4b9eb63a1d2b1074f2ba0b252b0cf80a` |
| Git tree of `finetune/` | `2b8c00fb427afe54d3ed2ef556df762ee2553cfa` |
| Program used for every run (`sim.exe`) | sha256 `d118391fcfdb6cd031a1f5fdb089e17832b7504eb31233e8aca70edd1e3f5ae3` |

`git rev-parse 693b8daf04ac3ae20afae54e079e9c2dcf5b7e67:examples/ub-transit-ai-dispatch/simulator` prints the same tree. The source
gained only labels, page text and one test after `sim.exe` was built; rebuilt, it gives identical results in all 120
model-free headline runs.

## Seeds

| Use | Seeds |
|---|---|
| Training labels (5,633 decisions; 3,099 used) | 1001-1300 |
| Choosing between model versions (seen before) | 101-120 |
| Headline test, run once | 201-220 |
| Confirmation, run once | 221-260 |
| Changed simulation, five cases, each run once | 301-340 |
| Training and Ollama sampling | 0 for training; temperature 0 when serving |

## Model and export

| Step | Setting |
|---|---|
| Base | `Qwen/Qwen3-1.7B`, revision `70d244cc86ccca08cf5af4e1e306ecf908b1ad5e` |
| Training data | `select_actions.py`: 4,163 rows, sha256 `37337511c6a4b115702e4c3d04db817d3d567fb82f0a29fd8b185f31bac78519` |
| Training | LoRA rank 16, alpha 32, dropout 0.05, learning rate 2e-4, 1 epoch, batch 1 with 8 accumulation steps, fp16 |
| GGUF | `convert_hf_to_gguf.py merged --outtype q8_0 --outfile dispatch-ft-q8_0.gguf`, llama.cpp `2613ce99748cd87b35b0048d032bdb2523d08540` |
| Fine-tuned model | sha256 `e42edfae96198880930dfb0e6bd1bc75e405258471321a5bd85d9689b4a341bd` |
| Untouched 1.7B, same export | sha256 `f66a7d32600b4ce63e17a228899b339c2593b07bb48f751c5dc6df42cecd57b1` |
| Untouched 4B | Ollama `qwen3:4b-instruct-2507-q4_K_M`, id `0edcdef34593` (4-bit, so not the same precision) |

Commands for every step are in [finetune/README.md](../finetune/README.md). Model weights are not in the repo.

## Versions

| Part | Version |
|---|---|
| Python | 3.12.10 |
| torch | 2.6.0+cu124 |
| transformers | 5.27.1 |
| peft | 0.22.0 |
| accelerate | 1.16.0 |
| tokenizers | 0.23.3 |
| safetensors | 0.8.0 |
| gguf | 0.19.0 |
| Ollama | 0.40.25 |
| Rust | 1.100.1 |
| GPU, driver | RTX 2070 SUPER 8 GB, 610.88 |
| System | Windows 11, 16 GB RAM |

## Rebuild the numbers and figures

```powershell
python check.py --recompute   # recomputes metrics.json from the committed runs, rebuilds everything, compares
```

## Caveats

- **Simulation only.** Nothing here shows how buses in Ulaanbaatar would behave. The simulator is too fast in the city
  centre: a one-time reading of the city's page showed 14.4 km/h there against about 21.6 km/h here.
- **Not significant is not equal.** On passenger-minutes lost the model and the rules could not be told apart. The
  intervals still allow a real gain or a real loss.
- **Peak wait got worse on the confirmation days,** and so did mean wait and riders delivered.
- **More standby buses.** The model used about two standby buses per run, the rules about one. The re-tuned rules also
  use about two, and the model could not be told apart from them. The case with no spare buses, in
  [the changed-simulation test](../results/2026-12-27-robustness/README.md), removes this difference.
- **Changed assumptions give a mixed answer.** Over five cases the model lost fewer passenger-minutes than the rules in two
  and was too close to call in three; its peak wait was worse in four and its mean wait in all five.
- **The first retrain failed.** Trained on all labels it lost clearly on development seeds; the one allowed fallback
  (standby/move decisions only) was chosen there, before the test seeds were run.
- **Low agreement with the judge.** The model makes the judge's exact choice less often than a constant answer would.
- **The judge is not a true optimum.** It looks one decision ahead, assumes rules afterwards, and samples 8 futures. It
  cannot run live as is.
- **One training run, one GPU.** A different training seed was not tried. Many comparisons are shown without
  correction for multiple testing.
- **4B repeatability.** Repeating the headline run gave identical results for both 1.7B models but not for the 4B.
- **Timing** covers one PC with nothing else running. Without the JSON schema both 1.7B models write at the same speed.
- **Mongolian wording** of the new dashboard label has not been reviewed.
