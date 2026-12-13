# Architecture

This document explains why the cluster is built this way. The README covers how to build it.

## 1. Context and constraints

Goal: a reproducible Kubernetes platform for local LLM inference and RAG on hardware people already own. That hardware is one
desktop with one consumer GPU, which also has to stay usable as a Windows machine.

| Constraint | Source | Effect on the design |
|---|---|---|
| One GPU, which is also the display GPU | Hardware | Exactly one OS owns the GPU at a time, so no sharing with a host |
| Windows 11 Pro host | Existing machine | No DDA. GPU-PV is paravirtual, not usable by Talos. **Bare metal is required** |
| One existing SATA disk, fully used by Windows | Hardware | Talos needs its own disk. The installer is restricted to NVMe |
| 8 GB VRAM, Turing (sm_75) | Hardware | No BF16, FP8 or FlashAttention-2. Model and KV-cache choices are budget-driven (section 4) |
| 16 GB system RAM | Hardware | No CPU offload of large models. Embeddings fit on the CPU (section 5) |
| Immutable, API-managed OS (Talos) | Choice | The driver can't be installed at runtime. It must be part of the OS image (section 2) |
| Windows is off while Talos runs | Consequence | Administration happens from a second device on the LAN |

## 2. GPU responsibility split

On mutable distributions the NVIDIA GPU Operator usually owns everything: it compiles the kernel driver in a container and
installs the container toolkit on the host. Neither works on Talos. The root filesystem is read-only, and kernel modules must be
built for and signed against the exact Talos kernel. So responsibility is split at the OS/cluster boundary:

| Layer | Owner | Artifact | Lifecycle |
|---|---|---|---|
| CPU microcode | Talos image | `siderolabs/amd-ucode` | `talosctl upgrade` |
| NVIDIA open kernel modules | Talos image | `siderolabs/nvidia-open-gpu-kernel-modules-production` + `machine.kernel.modules` | `talosctl upgrade` |
| User-space driver libs (`libcuda.so`, `nvidia-smi`), containerd `nvidia` runtime | Talos image | `siderolabs/nvidia-container-toolkit-production` | `talosctl upgrade` |
| `RuntimeClass nvidia` | Cluster manifest | `k8s/runtimeclass.yaml` | `kubectl apply` |
| Device plugin (`nvidia.com/gpu`), GPU feature discovery, DCGM exporter | GPU Operator | `driver.enabled=false`, `toolkit.enabled=false` | `helm upgrade` |
| Inference server | Workload | `k8s/ollama-values.yaml` | `helm upgrade` |

Request path of a GPU pod:

```
Pod spec: runtimeClassName: nvidia, limits nvidia.com/gpu: 1
   │
   ▼  kube-scheduler: binds to a node whose allocatable has nvidia.com/gpu ≥ 1     ← device plugin (GPU Operator)
   ▼  kubelet → containerd, handler "nvidia"                                         ← RuntimeClass
   ▼  nvidia-container-runtime: injects /dev/nvidia*, libcuda.so, nvidia-smi         ← toolkit (Talos extension)
   ▼  nvidia, nvidia_uvm kernel modules                                              ← kernel modules (Talos extension)
   ▼  RTX 2070 SUPER
```

Results of the split:
* **Driver version is an OS property.** It changes only through a new schematic id and `talosctl upgrade`. Helm can't drift it.
* **Builds are reproducible.** The same `schematic.yaml` always yields the same Image Factory id and image.
* **GPU scheduling is whole-device.** `nvidia.com/gpu` counts devices; it can't split memory. With one GPU, one pod (Ollama) holds
  it and multiplexes models inside the process. Time-slicing or MPS could share it across pods. They aren't used here, because a
  second VRAM tenant would break the budget in section 4.

## 3. Inference runtime: Ollama (llama.cpp), not vLLM

| Criterion | vLLM on sm_75 / 8 GB | Ollama (llama.cpp) |
|---|---|---|
| Native dtype | FP16 only (no BF16 on Turing) | GGUF quants (Q4_K_M, Q8_0, ...) |
| Attention kernels | No FlashAttention-2 (needs Ampere+); falls back to slower backends | Own FA kernels that run on sm_75 |
| KV-cache quantization | FP8 KV not supported on Turing | `q8_0` / `q4_0` KV with flash attention |
| Memory model | Preallocates a fixed fraction of VRAM per model | Loads and unloads models on demand |
| Several models on one GPU | One model per server | Swaps models within one server |
| Best at | High-concurrency batching | Single-user / low concurrency, many models |

This is a single-user homelab with several task-specific models and an 8 GB card, which matches Ollama's strengths. vLLM becomes the
better choice with Ampere-or-newer GPUs, more VRAM, and concurrent users.

## 4. VRAM budget

Card: 8 GiB ≈ **8.6 GB**. The OS is headless, so no display compositor reserves memory.

KV cache size = `layers × kv_heads × head_dim × 2 (K,V) × context × bytes/element`, with `q8_0` = 1.0625 bytes/element and
`f16` = 2.

| Model (quant, context) | Weights | KV cache | Runtime* | Total | Headroom |
|---|---|---|---|---|---|
| Qwen3-8B (Q4_K_M, 16K, KV q8_0): 36 L × 8 KV heads × 128 | ~5.2 GB | 1.28 GB | ~0.6 GB | **~7.1 GB** | ~1.5 GB |
| Qwen3-8B (Q4_K_M, 16K, KV **f16**) | ~5.2 GB | 2.42 GB | ~0.6 GB | ~8.2 GB | ~0.4 GB (too tight) |
| Qwen3-8B (Q4_K_M, **32K**, KV q8_0) | ~5.2 GB | 2.57 GB | ~0.6 GB | ~8.4 GB | ~0.2 GB (too tight) |
| Qwen3-4B-Instruct-2507 (Q8_0, 32K, KV q8_0) | ~4.3 GB | 2.57 GB | ~0.6 GB | **~7.5 GB** | ~1.1 GB |
| Qwen2.5-Coder-7B (Q4_K_M, 16K, KV q8_0): 28 L × 4 KV heads × 128 | ~4.7 GB | 0.50 GB | ~0.6 GB | **~5.8 GB** | ~2.8 GB |

\* CUDA context plus llama.cpp compute buffers. This is an estimate: confirm with `nvidia-smi` and `ollama ps` on your hardware and
update this table.

What the numbers mean:
* **The KV cache, not the weights, decides what fits.** Moving Qwen3-8B from f16 to q8_0 KV saves 1.1 GB, which is the
  difference between a usable margin and none.
* **`OLLAMA_NUM_PARALLEL=1`.** Every parallel slot adds a full KV cache.
* **Only one LLM is resident on the GPU at a time** (`OLLAMA_MAX_LOADED_MODELS=2` counts the CPU embedding model as the second).

### Why embeddings run on the CPU when they would fit on the GPU

`nomic-embed-text` is ~0.3 GB, so on paper it fits in the headroom. It still runs on the CPU (`num_gpu 0`) because:
1. **No eviction.** Ollama plans placement from its own conservative estimates. If it decides the LLM and the embedder don't both
   fit, it unloads the LLM, and reloading ~5 GB of weights adds seconds to the next chat request.
2. **Ingestion is bursty.** Batch-embedding thousands of chunks needs extra compute buffers exactly when headroom matters.
3. **Different SLOs.** Ingestion is throughput-bound and can be slow. Chat is latency-bound. A 137M-parameter encoder is cheap on 8
   CPU cores, and the GPU stays a single tenant with predictable latency.

## 5. System RAM budget (16 GB)

| Consumer | Estimate | Notes |
|---|---|---|
| Talos, etcd, control plane, kubelet | ~2.0 GB | Single node: control plane and workloads share RAM |
| GPU Operator (NFD, device plugin, DCGM exporter) | ~0.5 GB | |
| Ollama process (GPU model host-side state) | ~1.0 GB | Weights live in VRAM; host RSS is mostly buffers |
| Embedding model on CPU | ~0.5 GB | Weights plus batch buffers |
| Vector store (future, e.g. Qdrant) | 0.5–2 GB | Grows with corpus size |
| Page cache / headroom | rest | Model loads read GGUF files through the page cache |

Estimates. Measure with `kubectl top pod -A` and `talosctl memory`. The Ollama pod is capped at `11Gi` so a runaway load can't
starve etcd.

## 6. Pipeline pattern: tools first, the LLM synthesizes

On 8 GB the most reliable way to get good answers is to give the model less to do, not to use a bigger model:

```
 sources ──▶ deterministic ingestion (parse, chunk, metadata) ──▶ CPU embeddings ──▶ vector store
                                                                                     │
 user query ──▶ retrieval + structured tool calls (k8s API, files, metrics) ──▶ compact context
                                                                                     │
                                                                  GPU LLM: synthesize the answer
```
* Parsing, chunking, filtering and lookups are ordinary code: deterministic, testable and free.
* The GPU only does what needs a language model: tool selection and the final generation, with a short, relevant context.
  Short context keeps the KV cache inside the section 4 budget.

[examples/ub-transit-ai-dispatch](../examples/ub-transit-ai-dispatch/README.md) applies this pattern. A deterministic
simulator and rule-based controller do the routine work on the CPU. Retrieval runs on pgvector with CPU embeddings. The
LLM is called only on anomalies, gets compact telemetry, and its JSON actions are validated before they take effect.

## 7. Decision record

| # | Decision | Alternatives rejected | Why |
|---|---|---|---|
| D1 | Bare metal Talos on a dedicated NVMe | Hyper-V DDA, GPU-PV, Type-2 hypervisors | No supported PCIe GPU passthrough on Windows 11 Pro (section 1) |
| D2 | `diskSelector: type: nvme` | Device path (`/dev/sda`) | Device names aren't stable. A type selector structurally excludes the Windows SATA disk |
| D3 | NIC selected by `driver`, not MAC or name | `hardwareAddr`, interface name | Portable across identical builds; no per-machine identifiers in the repo |
| D4 | Driver and toolkit in the OS image | GPU Operator driver/toolkit containers | Read-only root; kernel-matched modules; driver version pinned with the OS |
| D5 | GPU Operator for device plugin + DCGM, plain device plugin as fallback | Device plugin only | Metrics and feature labels at no extra driver risk; fallback if validators fight the read-only root |
| D6 | Ollama (llama.cpp) | vLLM, TGI | Turing lacks BF16, FP8 and FA2; single-user, multi-model workload (section 3) |
| D7 | `q8_0` KV cache + flash attention | f16 KV | Saves ~1.1 GB at 16K on Qwen3-8B (section 4) |
| D8 | Embeddings on CPU | Embeddings on GPU | Avoids LLM eviction; separate throughput and latency SLOs (section 4) |
| D9 | `ClusterIP` for Ollama | NodePort / LoadBalancer | The Ollama API has no authentication |
| D10 | Single schedulable control-plane node | Separate control plane | One machine. HA is out of scope (section 8) |

## 8. Failure modes and limits

| Risk | Impact | Mitigation |
|---|---|---|
| Single node: etcd, control plane and workloads on one disk | Losing the disk loses the cluster | Keep `_out/` (secrets) private and backed up; `talosctl etcd snapshot db.snapshot` regularly; manifests are in git |
| Machine booted into Windows | Cluster is down | Expected with dual boot; schedule it. Nothing in the cluster assumes 24/7 uptime |
| VRAM overcommit (longer context, larger quant) | Ollama splits layers onto the CPU; throughput collapses | `ollama ps` shows GPU %; keep within the section 4 table |
| GPU Operator validators on read-only root | Operator never goes Ready | Device-plugin-only fallback (README step 4) |
| Image Factory unavailable | Can't build new images | Keep the last ISO and installer reference; the factory is only needed for builds and upgrades |
| Driver/kernel mismatch | Modules don't load | Can't happen by construction: modules ship in the same image as the kernel |

## 9. Security

* `_out/controlplane.yaml` holds the cluster CA keys. `_out/talosconfig` and `_out/kubeconfig` are full-admin credentials. They're
  git-ignored and must stay off shared storage, including on a phone used as the admin client.
* Talos has no SSH or shell; all access goes through its mTLS API. Keep port 50000 reachable only from the LAN.
* The Ollama API has no authentication. Expose it only through port-forwarding, or put an authenticating proxy in front of it.
* Namespaces are labelled `privileged` only where host access is required (`gpu-operator`, `local-path-storage`). Workloads stay
  under Talos's default `baseline` Pod Security.

## 10. Future work

* A general document-ingestion Job for RAG. The bus demo embeds only its built-in playbook.
* A chat UI (for example, Open WebUI) behind an authenticated ingress.
* A second node with a separate control plane, so the cluster survives the desktop booting into Windows.
* Measured throughput (tokens/s) per model, added to section 4.
