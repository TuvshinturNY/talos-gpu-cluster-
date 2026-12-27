# Ulaanbaatar bus bunching: AI headway dispatch demo

A self-contained Kubernetes demo for the [talos-gpu-cluster](../../README.md) node. It simulates a winter rush hour on
Peace Avenue (Enkhtaivan Avenue) in Ulaanbaatar, where a traffic jam bunches the buses. Three dispatch strategies run
side by side on the same passengers and the same jam:

| Mode | Strategy |
|---|---|
| **A · Static schedule** | Buses start evenly spaced, then run with fixed layovers and no headway control. |
| **B · Rule-based headway control** | Holds each bus at its stop until the bus ahead is ≥ 80% of the target headway away (max 3 min), and puts a standby bus into any gap wider than 2.2 headways. |
| **C · LLM-assisted dispatch** | B's holding rule as a safety layer, plus Qwen3-8B on Ollama as a supervisor. The LLM is called when something goes wrong and can hold, express, short-turn or dispatch standby buses. If it is slow or unreachable, B's rules take over. |

Mode B is included on purpose. The fair question for an LLM controller isn't "is it better than doing nothing?" but
"is it better than a simple rule?" The demo shows the answer for your hardware and model.

**The road is real; the traffic is not.** The route follows the actual streets (Moscow Street, then Peace Avenue,
11.7 km from Tavan Shar to Officers' Palace) and the eight stops are OpenStreetMap bus stops:

| Stop | Монгол |
|---|---|
| Tavan Shar | Таван шар |
| Sapporo | Саппоро |
| 10th Khoroolol | 10-р хороолол |
| West Crossroads | Баруун 4 зам |
| State Department Store | Улсын их дэлгүүр |
| Sukhbaatar Square | Сүхбаатарын талбай |
| East Crossroads | Зүүн 4 зам |
| Officers' Palace | Офицеруудын ордон |

> Passenger rates, the jam, the -30 °C effects, the 20-minute "freeze-risk" threshold and the dispatcher playbook are
> illustrative. None of it is live or recorded Ulaanbaatar data, and the threshold is not a medical guideline. Every
> result in this folder is a **simulated stress test**; [DATA.md](DATA.md) lists each input and its source.
> Route geometry: © OpenStreetMap contributors (ODbL), driving route computed with OSRM; see
> [`simulator/src/route.rs`](simulator/src/route.rs).

## What you'll see

Headless run, seed 42, 90 simulated minutes, jam from minute 8 to minute 33 (`cargo run --release -- compare`):

| | Peak wait | Mean wait | Mean headway CV | Riders delivered |
|---|---|---|---|---|
| A · Static schedule | 34.2 min | 6.1 min | 1.14 | 1,454 |
| B · Rule-based | 26.0 min | 3.9 min | 0.78 | 1,589 |
| C · without the LLM (fallback) | 26.0 min | 3.9 min | 0.78 | 1,589 |

* **Mode A bunches.** The jam stacks buses bumper to bumper near Sapporo. Once it clears, the bunch stays together: the
  lead bus finds every platform full and dwells longer, while the buses behind find them empty and catch up. By 09:00
  the westbound side has a 32.6-minute wait and 36 riders have waited over 20 minutes.
* **Mode B recovers part of it**, at the price of 85 holds: the longest wait at 09:00 is 16.1 minutes, and nobody has
  waited over 20.
* **Mode C** equals B when the LLM is off; that is the fallback. With Ollama running, its decisions, latency and
  how stale each decision was appear in the dispatch log. Whether it beats B is what the demo measures. No result is
  claimed here.

## Architecture

```
            ┌──────────────── namespace ub-transit-demo (Pod Security: restricted) ──────────────┐
 browser ──▶│ Service ub-transit-sim (NodePort 30080)                                           │
 (laptop,   │   └─ ub-transit-sim · Rust binary, CPU only, ~7 MiB RSS                           │
  phone)    │        ├─ simulation: 3 modes × 16 buses, 1 s steps, ×20 clock, deterministic seed │
            │        ├─ /api/state polled by the dashboard every 0.5 s                          │
            │        ├─ on anomaly ──▶ retrieval ──▶ LLM ──▶ validator ──▶ mode C                │
            │        └─ audit log ──▶ postgres (pgvector) · StatefulSet · CPU only · 2 Gi       │
            └───────────────┬────────────────────────────────────────────────────────────────┘
                            │ HTTP
            ┌───────────────▼──── namespace ai ─────────────────────────────────────────┐
            │ Ollama (the cluster's only GPU consumer)                                    │
            │   qwen3:8b         Q4_K_M, 16K ctx, q8_0 KV  → GPU, ~7.1 GB of 8.6 GB VRAM   │
            │   nomic-embed-text options.num_gpu = 0        → CPU, 0 VRAM                  │
            └─────────────────────────────────────────────────────────────────────────────┘
```

**VRAM rule: only the chat model touches the GPU.** The simulation, PostgreSQL and the embedding model all run on
the CPU. Embedding requests pass `"options": {"num_gpu": 0}`, so the embedding model is never placed in VRAM and
can never evict Qwen3-8B. The memory budget behind this is in
[docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md#4-vram-budget).

### Decision loop (mode C)

1. Every simulated minute, mode C checks its **triggers**: jam active, ≥ 3 buses bunched, headway CV ≥ 0.45, or
   longest wait ≥ 75% of the freeze-risk threshold. It asks at most once per `LLM_COOLDOWN_S` (180 simulated
   seconds), with one request in flight at a time.
2. **Retrieval:** a short query built from the triggers is embedded on the CPU, and the three nearest
   [playbook rules](simulator/src/knowledge.rs) come from pgvector (`<=>` cosine distance). Without a database, keyword
   overlap is used instead.
3. **LLM call:** `POST /api/chat` with the system prompt, compact telemetry (< 6 KB, about 1.5k tokens) and the rules.
   `format` is the JSON schema below, `think: false`, `temperature: 0`, fixed seed. `num_ctx` is left unset on
   purpose: a context size different from the server's `OLLAMA_CONTEXT_LENGTH` would force a model reload.
4. **Validation:** each action is checked against the *current* state, which may be a minute or two newer than the
   telemetry, and then applied or rejected with a reason.
5. **Audit:** request, retrieved rules, decision, outcomes, latency and staleness go to `dispatch_decisions`.

The simulation does not pause for the LLM. At ×20, a 6-second answer is 2 simulated minutes late, and the log shows
that staleness on every decision. Lower `SIM_SPEED` to give the model more time.

### Prompt and output contract

System prompt (full text in [`simulator/src/llm.rs`](simulator/src/llm.rs)): the model is a dispatch supervisor at
-30 °C, the longest wait matters more than the average, a rule already holds close followers, and it may use these
actions:

| Action | Fields | Validator |
|---|---|---|
| `HOLD_AT_STOP` | `bus_id`, `seconds` | clamped to 30–180 s; rejected if the bus is > 85% full; overrides the rule hold once |
| `EXPRESS_SKIP` | `bus_id`, `stops` | clamped to 1–3; rejected if a terminal is among the skipped stops or the bus is short-turning |
| `SHORT_TURN` | `bus_id` | needs an intermediate stop ahead; bus ≤ 50% full (riders transfer); max one per 10 simulated min |
| `DISPATCH_STANDBY` | `terminal` | `TAVAN_SHAR` or `OFFICERS_PALACE`; needs a standby bus |
| `NO_ACTION` | | |

At most 3 actions per decision. Unknown bus ids, unknown actions and malformed items are rejected individually, so
one bad action doesn't void the others.

Schema passed as Ollama's `format`:

```json
{
  "type": "object",
  "properties": {
    "assessment": {"type": "string"},
    "actions": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "action": {"type": "string", "enum": ["HOLD_AT_STOP", "EXPRESS_SKIP", "SHORT_TURN", "DISPATCH_STANDBY", "NO_ACTION"]},
          "bus_id": {"type": "string"},
          "seconds": {"type": "integer"},
          "stops": {"type": "integer"},
          "terminal": {"type": "string", "enum": ["TAVAN_SHAR", "OFFICERS_PALACE"]},
          "reason": {"type": "string"}
        },
        "required": ["action", "reason"]
      }
    }
  },
  "required": ["assessment", "actions"]
}
```

Telemetry shape (one bus and one stop shown; values illustrative):

```json
{"sim_clock":"07:52","outside_temp_c":-30.0,"triggers":["traffic jam active","4 buses bunched","headway CV 1.01"],
 "target_headway_min":3.7,
 "jam":{"active":true,"segment":"Sapporo -> 10th Khoroolol","direction":"eastbound","speed_factor":0.15,"minutes_remaining":11.0},
 "kpis":{"max_wait_east_min":13.9,"max_wait_west_min":3.1,"freeze_risk_riders":0,"bunched_buses":4,"headway_cv":1.01,"in_service":12,"standby_available":2},
 "buses_in_route_order":[{"id":"B03","direction":"eastbound","location":"between Sapporo and 10th Khoroolol","status":"RUN",
   "load_pct":64,"gap_ahead_min":0.1,"gap_behind_min":0.1,"in_jam":true}],
 "worst_stops":[{"stop":"Sapporo","direction":"eastbound","waiting":49,"longest_wait_min":13.9}]}
```

### Data model (PostgreSQL + pgvector)

| Table | Contents |
|---|---|
| `playbook_rules` | 10 synthetic dispatcher rules with `vector(768)` embeddings (nomic-embed-text, `search_document:` prefix) |
| `dispatch_decisions` | one row per LLM call: triggers, telemetry, retrieved rule ids, decision and outcomes (`jsonb`), latency, error |
| `telemetry_snapshots` | KPIs of every mode every 5 simulated minutes |

The app creates the schema itself and retries for 5 minutes while PostgreSQL or Ollama start. Without `PGHOST` it runs
with no database.

## LLM modes and evaluation

`LLM_MODE` selects how mode C uses the model:

| `LLM_MODE` | The LLM... |
|---|---|
| `actions-v1` | issues per-bus actions with the original static schema and prompt (baseline v1) |
| `actions` | issues per-bus actions with a schema built per request: only buses in service, required fields per action type, standby only while one is left, at most two actions |
| `policy` (default) | sets the rule's hold target and maximum hold for a regime (normal / jam / recovery) with a validity window, and may release a standby bus; the rule keeps sole authority over holds |
| `policy-v2` | same choices with a compact answer (no free text, about 30 tokens, ~0.9 s) and guidance from a 15-minute counterfactual diagnosis; that guidance turned out to be short-sighted, so it does worse than `policy` |
| `placebo` | no LLM: random settings at the same moments, as an evaluation control |

Compare them on equal terms with the lockstep evaluation. The simulation pauses while the model answers, every
mode sees the same seeds, and differences against mode B come with bootstrap 95% confidence intervals:

```sh
cargo run --release -- eval --seeds 20 --variants a,b,actions-v1,actions,policy,placebo --out results/my-run
# rules re-tuned from diagnosis, and diagnosis of every policy decision against all 48 alternatives:
cargo run --release -- eval --seeds 10 --variants b,b-tuned,policy --diagnose --out results/my-diagnosis
```

Latest results ([2026-12-15](results/2026-12-15-v2-eval/README.md), 20 seeds): v2 raised the share of LLM actions
that pass the safety check from 43% to 80% (per-bus) and 100% (policy), and halved latency to about 1 s. Policy mode
is the best LLM mode and beats the random placebo in 16 of 20 seeds, **but no LLM mode beats the plain rules yet**.
Decision diagnosis and policy-v2 ([2026-12-15](results/2026-12-15-policy-v2-eval/README.md)): the LLM's policy
choices were worse than the defaults in 69% of decisions. Guidance learned from a 15-minute look-ahead made things
worse over whole runs, so oracle labels for fine-tuning must score the full run.

Changed-simulation test ([2026-12-27](results/2026-12-27-robustness/README.md)): does the fine-tuned model hold up with
slower traffic, more passengers, fewer buses or no spares? Mixed: see its findings.

Earlier record: [baseline v1](results/2026-12-13-baseline-v1/README.md).

## Deploy

Prerequisites: the cluster from the [repository README](../../README.md), steps 1–6. That includes the `nvidia`
RuntimeClass, `local-path` storage and Ollama with `qwen3:8b` and `nomic-embed-text` pulled.

**1. Publish the image.** Push the repository to GitHub. The [workflow](../../.github/workflows/ub-transit-sim.yml) tests
the crate and pushes `ghcr.io/<owner>/ub-transit-sim`. To publish a version, tag it:

```sh
git tag ub-transit-sim-v0.1.0 && git push origin ub-transit-sim-v0.1.0
```
GHCR packages are private by default. Make the package public, or add an `imagePullSecret`.
[`k8s/kustomization.yaml`](k8s/kustomization.yaml) points to `ghcr.io/tuvshinturny/ub-transit-sim`. In a fork, change
`newName` to your own owner, in lowercase (registry names can't contain capitals).

To build without CI instead (Talos can't build images, so build elsewhere and push):
```sh
docker build -t ghcr.io/<owner>/ub-transit-sim:0.1.0 simulator/ && docker push ghcr.io/<owner>/ub-transit-sim:0.1.0
```

**2. Generate the database password** (git-ignored file, never committed):

```sh
cd examples/ub-transit-ai-dispatch/k8s
echo "POSTGRES_PASSWORD=$(openssl rand -hex 24)" > postgres.env
```
PowerShell: see [`k8s/postgres.env.example`](k8s/postgres.env.example).

**3. Apply:**

```sh
kubectl apply -k examples/ub-transit-ai-dispatch/k8s/
kubectl -n ub-transit-demo rollout status statefulset/postgres
kubectl -n ub-transit-demo rollout status deployment/ub-transit-sim
```

**4. Open the dashboard** at `http://<node-ip>:30080` (`http://192.168.1.20:30080` with the repository defaults), from
a laptop or phone on the same network.

### Hybrid mode: Ollama outside the cluster

If the cluster has no GPU (for example Talos in a Hyper-V VM, see the
[repository README](../../README.md#hybrid-mode-no-spare-disk)), point the demo at an Ollama on another machine:

```sh
# edit OLLAMA_URL and LLM_MODEL in the overlay first
kubectl apply -k examples/ub-transit-ai-dispatch/overlays/external-ollama/
```
The overlay switches to `qwen3:4b-instruct-2507-q4_K_M`, because a desktop also uses part of the VRAM, and raises the
LLM timeout to 180 s: the first call after Ollama starts loads the model and took about 146 s on an RTX 2070 SUPER.

## Dashboard

* **The question first.** The page opens with a one-sentence answer: which method has the shortest longest-wait right
  now. Below it: a ranked comparison, a live map, a chart over the morning and a plain-language decision feed.
* **Real map.** OpenStreetMap tiles (loaded by the viewer's browser, so the map background needs internet; buses still
  move without it), the real route, bus icons on their side of the road, bubbles at stops sized by waiting riders and
  colored by the longest wait.
* **English and Mongolian.** Switch at the top right, or open `?lang=mn`. Everything except the AI's free-text
  reasoning is translated: decisions and safety-check results come from the API as codes and are worded by the page.
* **Controls** (when `ALLOW_CONTROLS=true`): pause, speed ×5 to ×40 (`POST /api/speed?value=N`), start the jam,
  restart.
* No build step: one HTML file plus a vendored copy of [Leaflet](https://leafletjs.com) 1.9.4 (BSD-2-Clause, see
  `simulator/static/vendor/LICENSE-leaflet.txt`), embedded in the binary.

## Verify

```sh
# Simulator is up, and the knowledge store says "connected" and "nomic-embed-text on CPU (num_gpu=0)"
kubectl -n ub-transit-demo logs deploy/ub-transit-sim | grep -E "listening|knowledge store"

# VRAM rule: qwen3:8b on 100% GPU, nomic-embed-text on 100% CPU
kubectl -n ai exec deploy/ollama -- ollama ps

# GPU memory: only Ollama's process, about 7 GB
kubectl -n ai exec deploy/ollama -- nvidia-smi --query-gpu=memory.used,memory.total --format=csv

# LLM decisions recorded, with latency
kubectl -n ub-transit-demo exec statefulset/postgres -- psql -U transit -d transit -c \
  "SELECT count(*) AS decisions, round(avg(latency_ms)) AS avg_ms, count(error) AS failed FROM dispatch_decisions;"

# Which playbook rules retrieval picks most often
kubectl -n ub-transit-demo exec statefulset/postgres -- psql -U transit -d transit -c \
  "SELECT r AS rule, count(*) FROM dispatch_decisions, jsonb_array_elements_text(rules) r GROUP BY r ORDER BY 2 DESC;"
```

If the dispatch log shows "LLM unavailable", check `OLLAMA_URL` in the ConfigMap and that the models are pulled
(`ollama list`).

## Run locally (no Kubernetes)

Needs Rust (stable). With no `PGHOST` there's no database, and retrieval uses keyword matching.

```sh
cd examples/ub-transit-ai-dispatch/simulator
cargo test
cargo run --release -- compare                                  # headless table above
LLM_ENABLED=false cargo run --release                           # dashboard at http://localhost:8080
OLLAMA_URL=http://localhost:11434 cargo run --release           # with a local Ollama
```
On Windows, the GNU toolchain also needs GNU binutils (for example WinLibs MinGW-w64) on `PATH`. The MSVC toolchain
needs the Visual Studio C++ Build Tools.

## Configuration

All settings are environment variables, set in the [ConfigMap](k8s/simulator-deployment.yaml).

| Variable | Default | Meaning |
|---|---|---|
| `SIM_SPEED` | `20` | simulated seconds per real second |
| `SIM_DURATION_MIN` | `90` | the run restarts after this many simulated minutes |
| `SIM_SEED` | `42` | random seed shared by all modes |
| `TRAFFIC_KMH` | `24` | average driving speed outside jams, before the cold slows it |
| `DEMAND_SCALE` | `1` | multiplies every passenger arrival rate |
| `OUTSIDE_TEMP_C` | `-30` | slows driving (10% at -30 °C) and boarding (+50%) |
| `FLEET_SIZE` / `STANDBY_BUSES` | `16` / `2` | |
| `JAM_START_MIN` / `JAM_DURATION_MIN` / `JAM_SPEED_FACTOR` | `8` / `25` / `0.15` | eastbound Sapporo → 10th Khoroolol |
| `FREEZE_RISK_WAIT_MIN` | `20` | illustrative long-wait threshold |
| `LLM_ENABLED` | `true` | `false` runs mode C on rules only |
| `LLM_MODE` | `policy` | `actions-v1`, `actions`, `policy`, `policy-v2` or `placebo` (see "LLM modes and evaluation") |
| `OLLAMA_URL` | `http://ollama.ai.svc.cluster.local:11434` | |
| `LLM_MODEL` / `EMBED_MODEL` | `qwen3:8b` / `nomic-embed-text` | |
| `LLM_TIMEOUT_S` / `LLM_COOLDOWN_S` | `90` / `180` | timeout in real seconds, cooldown in simulated seconds |
| `PGHOST`, `PGPORT`, `PGUSER`, `PGDATABASE`, `PGPASSWORD` | unset | the database is optional; the password comes from the Secret |
| `ALLOW_CONTROLS` | `true` | shows the Restart and Start-jam buttons |
| `PORT` | `8080` | |

## Security notes

* Both pods meet the `restricted` Pod Security profile: non-root, no capabilities, read-only root filesystem for the
  simulator, distroless image with no shell.
* The database password exists only in your local `postgres.env` and the generated Secret.
* The dashboard exposes synthetic data only. Its two buttons can restart the run and start a jam; set
  `ALLOW_CONTROLS=false` for a read-only display. To publish it, follow [PUBLIC.md](PUBLIC.md); don't forward the node port. Ollama is never exposed through this demo.
* Flannel, Talos's default CNI, does not enforce NetworkPolicy, so the database is isolated by namespace and
  credentials, not by network policy.

## Layout

```
simulator/
  src/corridor.rs     stops (OpenStreetMap), distances along the road, loop geometry
  src/route.rs        the road path, 222 points (OSRM over OpenStreetMap, ODbL)
  src/scenario.rs     synthetic days: time slots, traffic patterns, random jams and crowds
  src/sim.rs          simulation engine and KPIs
  src/eval.rs         multi-seed evaluation, full-run judge, fine-tuning labels
  src/controllers.rs  modes A/B/C, action validator
  src/llm.rs          Ollama client, prompt, schema
  src/knowledge.rs    playbook, CPU embeddings, pgvector, audit log
  src/runner.rs       three modes on one clock
  src/server.rs       axum API, real-time clock, LLM tasks
  static/index.html   dashboard, English and Mongolian (no build step; embedded in the binary)
  static/vendor/      Leaflet 1.9.4 and its license
  tests/behaviour.rs  behavioural tests (bunching, rule benefit, validation, fallback)
  tests/public_api.rs what visitors can see and do on a read-only dashboard
  Dockerfile          rust:1-slim build → distroless/cc runtime
finetune/             LoRA fine-tuning of Qwen3-1.7B on judge labels
results/              dated evaluation results
DATA.md               where each input comes from (what is real, what is synthetic)
k8s/                  namespace, postgres-pgvector, simulator, kustomization (base)
overlays/external-ollama/  use an Ollama outside the cluster (hybrid mode)
overlays/public/      read-only dashboard through a Cloudflare Tunnel (see PUBLIC.md)
```
