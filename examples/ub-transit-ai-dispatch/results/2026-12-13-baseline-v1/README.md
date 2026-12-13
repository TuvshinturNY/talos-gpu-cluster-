# Baseline v1: first LLM dispatch results (2026-12-13)

The first recorded run of mode C (AI-assisted dispatch) against real hardware, kept as the reference point for every
later change to the prompt, model or controller. **One run, one seed, 61 simulated minutes.** It describes this setup;
it does not establish how good LLM dispatch is in general.

## What ran

| Part | Spec |
|---|---|
| Simulator | `ghcr.io/tuvshinturny/ub-transit-sim:sha-4ce06ed` (commit `4ce06ed`) |
| Corridor | Real route: Tavan Shar → Officers' Palace, 11.7 km, 8 stops (OpenStreetMap) |
| Simulation | 16 buses + 2 standby, seed 42, −30 °C, jam eastbound Sapporo → 10th Khoroolol from 07:38 to 08:03 at 15% speed, clock ×20 |
| LLM | `qwen3:4b-instruct-2507-q4_K_M` (Ollama digest `0edcdef34593`, 4.0B parameters, Q4_K_M, 2.4 GB) |
| LLM runtime | Ollama 0.40.22 for Windows, CUDA, on the host (hybrid mode) |
| GPU | NVIDIA GeForce RTX 2070 SUPER, 8 GB, driver 610.88; Windows desktop running alongside |
| Ollama settings | `OLLAMA_FLASH_ATTENTION=1`, `OLLAMA_KV_CACHE_TYPE=q8_0`, `OLLAMA_CONTEXT_LENGTH=8192`, `OLLAMA_NUM_PARALLEL=1`, `OLLAMA_MAX_LOADED_MODELS=2`, `OLLAMA_KEEP_ALIVE=30m` |
| Request | `/api/chat`, `think: false`, `temperature: 0`, `seed: 42`, JSON schema as `format`, system prompt from `simulator/src/llm.rs` at `4ce06ed` |
| Triggers | jam active, ≥ 3 buses bunched, headway CV ≥ 0.45, or longest wait ≥ 15 min; cooldown 180 simulated s; one request in flight |
| Retrieval | `nomic-embed-text` (F16) on CPU via `options.num_gpu = 0`, pgvector cosine search, top 3 of 10 playbook rules |
| Cluster | Talos v1.11.3, Kubernetes v1.34.1, single-node Hyper-V VM (4 vCPU, 4 GB), no GPU in the cluster |

## Results at 08:31 (61 simulated minutes, run `947ddbaf`)

| | Peak wait | Mean wait | Waiting > 20 min now | Bunched now | Mean headway CV | Delivered | Holds | Express | Standby used |
|---|---|---|---|---|---|---|---|---|---|
| A · Fixed timetable | 29.5 min | 4.8 min | 5 | 11 | 0.94 | 901 | 0 | 0 | 0 |
| B · Rule-based | **26.0 min** | **3.8 min** | 0 | **4** | **0.71** | 893 | 48 | 0 | 2 |
| C · AI-assisted | 27.4 min | 4.0 min | 0 | 6 | 0.87 | 875 | 57 | 1 | 2 |

**C did not beat B.** It improved on the fixed timetable (peak −2.1 min, mean −0.8 min, nobody waiting over 20 min),
but its buses were less evenly spaced than B's (CV 0.87 vs 0.71), it delivered 18 fewer riders, and it held buses
9 more times.

### LLM behaviour (all 19 decisions logged for the run, 07:38–08:37, from Postgres)

The decision log continues 6 minutes past the KPI snapshot above, because the run kept going after capture; 17 of the
19 decisions fall before 08:31.

| Metric | Value |
|---|---|
| Decisions | 19, none failed |
| Latency | median 2.14 s, p95 2.53 s, max 3.62 s |
| Staleness when applied | 1.09 simulated minutes on average |
| Actions proposed | 41 |
| Accepted by the safety check | **20 (49%)** |

| Action | Accepted | Blocked (reason) |
|---|---|---|
| HOLD_AT_STOP | 17 | 2 (no bus id given) |
| DISPATCH_STANDBY | 2 | 13 (no standby bus left), 3 (no terminal given) |
| EXPRESS_SKIP | 1 | 1 (would skip a terminal) |
| SHORT_TURN | 0 | 2 (no bus id given) |

## What this says about the LLM

1. **It spends scarce resources at once.** Both standby buses were sent in the first two decisions (07:38, 07:41),
   before the jam had built up, although the retrieved rule says to keep one in reserve. It then asked for a standby
   bus 13 more times, with none left. The telemetry does show `standby_available: 0`; the model ignored it.
2. **It leaves required fields empty.** Seven actions, all from 08:25 on, had no `bus_id` or no `terminal`. The JSON
   schema makes only `action` and `reason` required, so the model is allowed to omit them; the safety check then
   rejects the action. (The check reports these as "bus not in service" and "unknown terminal".)
3. **It defaults to holding.** 17 of 20 accepted actions are holds (9 × 120 s, 8 × 60 s), stacked on top of the
   rule's own holds. That slows the whole line, which matches the higher CV and lower throughput than B.
4. **It is fast enough.** About 2.1 s per decision on a 4B model is not the bottleneck. Decision quality is.

## Early snapshot (07:45, from the dashboard)

A reader's copy of the "All numbers" table early in a run (Mongolian UI), before the jam had built up:

| Арга | Хамгийн урт хүлээлт | Дундаж | 20+ мин | Бөөгнөрсөн | CV | Хүргэсэн | Хүлээлгэсэн | Нөөц |
|---|---|---|---|---|---|---|---|---|
| Тогтмол хуваарь | 7.7 мин | 1.9 мин | 0 | 2 | 0.46 | 53 | 0 | 0 |
| Дүрэмт зохицуулалт | 7.4 мин | 1.9 мин | 0 | 0 | 0.39 | 54 | 3 | 0 |
| Хиймэл оюунтай зохицуулалт | 7.4 мин | 1.8 мин | 0 | 2 | 0.48 | 54 | 5 | 2 |

It already shows the pattern above: C had used both standby buses within the first minutes.

## Caveats

* One run and one seed. The run was restarted twice by a dashboard viewer in its first 32 simulated seconds, and its
  clock speed was changed during the run, so LLM staleness in simulated minutes was not constant. Capture stopped at
  61 of 90 minutes.
* Mode C's results depend on wall-clock LLM latency, so they are not exactly reproducible. A lockstep evaluation mode
  (simulation pauses while the model answers) is needed before comparing versions properly.

## Files

* `state-at-08-31.json`: the full `/api/state` response at capture time (KPIs, time series, last 25 decisions).
* `llm-decisions.json`: every decision of the run with its telemetry, retrieved rules, the model's answer and the
  safety-check outcome per action. Use it to replay prompts offline when changing the prompt or model.
