# talos-gpu-cluster

A single-node, bare-metal [Talos Linux](https://www.talos.dev) Kubernetes cluster for local LLM inference on one consumer
NVIDIA GPU. It is built to run on a desktop that keeps its existing Windows install on a separate disk.

* **Immutable GPU stack.** The NVIDIA open kernel modules and the container toolkit are baked into the OS image through a Talos
  Image Factory schematic. The NVIDIA GPU Operator runs with `driver.enabled=false` and `toolkit.enabled=false`.
* **Disk-isolated dual boot.** Talos can only install to NVMe. The Windows SATA disk is never selected.
* **Sized for 8 GB VRAM.** Ollama (llama.cpp) with flash attention and a `q8_0` KV cache. Embeddings run on the CPU, so they
  never compete with the LLM for VRAM.

Design decisions, trade-offs and the full memory budget: **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**.

```
 Image Factory ──schematic.yaml──▶ metal ISO + installer image (kernel + NVIDIA modules + toolkit)
                                              │
 talosctl gen config + patches/node.yaml ─────▶ Talos node (bare metal, NVMe)
                                              │
                         ┌────────────────────┴─────────────────────┐
                         │ Kubernetes (single node, control plane     │
                         │ schedulable)                               │
                         │  GPU Operator (device plugin, DCGM)        │
                         │  RuntimeClass nvidia                       │
                         │  local-path-provisioner                    │
                         │  Ollama ── GPU: Qwen3 / Qwen2.5-Coder      │
                         │         └─ CPU: nomic-embed-text           │
                         └────────────────────────────────────────────┘
                                              ▲
 Admin client (laptop or phone) ── talosctl / kubectl / helm over the LAN
```

## Repository layout

| Path | Purpose |
|---|---|
| `schematic.yaml` | Image Factory schematic: `amd-ucode`, `nvidia-open-gpu-kernel-modules-production`, `nvidia-container-toolkit-production` |
| `patches/node.yaml` | Machine config patch: install disk selector, static network, NVIDIA kernel modules, storage mount, control-plane scheduling |
| `k8s/runtimeclass.yaml` | `RuntimeClass nvidia` |
| `k8s/gpu-test-pod.yaml` | Acceptance test: `nvidia-smi` in a pod |
| `k8s/local-path-config.patch.yaml` | Points local-path-provisioner at the kubelet-mounted path |
| `k8s/ollama-values.yaml` | Ollama Helm values sized for 8 GB VRAM |
| `docs/ARCHITECTURE.md` | Constraints, decisions, memory budget, failure modes |
| `patches/hyperv-vm.yaml` | Machine config patch for hybrid mode: Talos in a Hyper-V VM, no GPU |
| `scripts/hyperv/New-TalosVm.ps1` | Creates that VM, plus a firewall rule that lets only the VM reach Ollama on the host |
| `examples/ub-transit-ai-dispatch/` | Demo workload: Ulaanbaatar bus-bunching simulation (Rust) with rule-based vs LLM-assisted dispatch, pgvector, CPU embeddings |

## Examples

* **[Ulaanbaatar bus-bunching and AI headway dispatch](examples/ub-transit-ai-dispatch/README.md).** A Rust
  simulator runs three dispatch strategies side by side through a winter traffic jam on Peace Avenue: fixed schedule,
  rule-based holding, and Qwen3-8B as an LLM supervisor. The simulator, PostgreSQL/pgvector and the embeddings stay on
  the CPU, so the 8 GB GPU serves only the dispatch LLM. Deploys with `kubectl apply -k`.

## Reference hardware

| Component | Reference build | What matters |
|---|---|---|
| CPU | AMD Ryzen 7 2700X (8C/16T) | Runs embeddings and Kubernetes system pods. `amd-ucode` is in the schematic; use `intel-ucode` on Intel |
| RAM | 16 GB DDR4 | About 13 GB is left for workloads. Enable XMP/DOCP: CPU work is memory-bandwidth-bound |
| Board | ASUS PRIME X470-PRO | Needs a free M.2 slot for the Talos disk |
| GPU | RTX 2070 SUPER, 8 GB, sm_75 (Turing) | Turing is the oldest architecture the open kernel modules support |
| Disks | SATA SSD (Windows) + **new NVMe (Talos)** | Talos wipes its whole install disk |
| NIC | Intel I211 (`igb`) | Selected by driver in `patches/node.yaml` |
| Host OS | Windows 11 Pro, dual boot | See "Why bare metal" |

## Why bare metal

| Option | Result on Windows 11 Pro + GeForce |
|---|---|
| Hyper-V **DDA** (PCIe passthrough) | Not available: DDA is supported only on Windows Server |
| Hyper-V / WSL2 **GPU-PV** | Gives guests a paravirtual `dxgkrnl` device, not a PCIe GPU. The NVIDIA Linux kernel modules can't bind to it, and Talos doesn't ship dxgkrnl |
| VirtualBox / VMware Workstation | No supported passthrough of a consumer GPU on a Windows host |
| **Bare metal on a second disk** | Works. The GPU belongs to Talos while it runs, and Windows boots from its own disk when you choose it |

Consequence: while the machine runs Talos, Windows is off. You need **a second device on the LAN** to administer the cluster
(see "Admin client").

## Parameters

Change these before you start. Everything else is generic.

| Parameter | Default | Where |
|---|---|---|
| Talos version | `v1.11.3` | Step 1 URLs, `--install-image`. Match your `talosctl` client version |
| Node IP / prefix | `192.168.1.20/24` | `patches/node.yaml`. Reserve it outside the router's DHCP pool |
| Gateway / DNS | `192.168.1.1` | `patches/node.yaml` |
| NIC selector | `driver: igb` | `patches/node.yaml`. Find yours with `talosctl get links --insecure -n <maintenance-ip> -o yaml` |
| Install disk | `type: nvme` | `patches/node.yaml`. If your Talos disk is not the only NVMe drive, select by `model` or `serial` instead |
| CPU microcode | `amd-ucode` | `schematic.yaml` |

## Prerequisites

* A dedicated NVMe drive for Talos.
* BIOS: virtualization (SVM/VT-x) on, UEFI boot, Secure Boot **off** (or build a SecureBoot image from the factory),
  XMP/DOCP on.
* An admin client with `talosctl` (same version as the node), `kubectl` and `helm`. `jq` is optional.
* A USB stick for the installer ISO.

## Admin client

Any machine on the LAN works. To use an Android phone with [Termux](https://termux.dev):

```sh
pkg update && pkg install kubectl helm curl
curl -LO https://github.com/siderolabs/talos/releases/download/v1.11.3/talosctl-linux-arm64
chmod +x talosctl-linux-arm64 && mv talosctl-linux-arm64 "$PREFIX/bin/talosctl"
talosctl version --client
```
* If `pkg` doesn't offer `kubectl` or `helm`, install their official `linux-arm64` binaries in the same way.
* Use IP addresses, not hostnames. Android has no `/etc/resolv.conf`, and Go binaries in Termux can fail DNS lookups.
* `talosconfig` and `kubeconfig` are full-admin credentials. Move them over USB (`adb push`) or `scp`, never through chat apps or
  cloud drives. Keep them in Termux's private home, not shared storage.
* If the phone can't reach the node, check that the router isn't isolating Wi-Fi clients from wired ones.

Steps 1 and 2 (build the image, generate config) can run on the Windows side before the first Talos boot.

## 1. Build the boot image

```sh
SCHEMATIC_ID=$(curl -s -X POST --data-binary @schematic.yaml https://factory.talos.dev/schematics | jq -r .id)
echo "$SCHEMATIC_ID"
curl -L -o talos-gpu.iso "https://factory.talos.dev/image/${SCHEMATIC_ID}/v1.11.3/metal-amd64.iso"
```
On Windows PowerShell:
```powershell
$SCHEMATIC_ID = (curl.exe -s -X POST --data-binary "@schematic.yaml" https://factory.talos.dev/schematics | ConvertFrom-Json).id
curl.exe -L -o talos-gpu.iso "https://factory.talos.dev/image/$SCHEMATIC_ID/v1.11.3/metal-amd64.iso"
```
The same schematic always returns the same id, so the image is reproducible from this file.

Write the ISO to USB (Rufus in DD mode, balenaEtcher, or `dd`). Boot the machine from it. Talos starts in maintenance mode and shows
its DHCP address on the console (`MAINT_IP` below).

## 2. Generate and apply the machine config

```sh
MAINT_IP=192.168.1.xx
talosctl get disks --insecure -n $MAINT_IP     # confirm the NVMe target and the SATA disk you must not touch
talosctl get links --insecure -n $MAINT_IP     # confirm the NIC driver matches patches/node.yaml

talosctl gen config talos-gpu https://192.168.1.20:6443 \
  --config-patch @patches/node.yaml \
  --install-image "factory.talos.dev/metal-installer/${SCHEMATIC_ID}:v1.11.3" \
  --output-dir _out

talosctl apply-config --insecure -n $MAINT_IP --file _out/controlplane.yaml
```
`_out/` holds the cluster secrets and is git-ignored. Back it up somewhere private. The node installs to NVMe, reboots and comes up
on `192.168.1.20`. Remove the USB stick, or put NVMe first in the boot order. To start Windows, pick its disk in the firmware boot menu.

## 3. Bootstrap Kubernetes

```sh
export TALOSCONFIG=$PWD/_out/talosconfig
talosctl config endpoint 192.168.1.20
talosctl config node 192.168.1.20
talosctl bootstrap
talosctl health --wait-timeout 10m
talosctl kubeconfig _out/kubeconfig
export KUBECONFIG=$PWD/_out/kubeconfig
kubectl get nodes -o wide
```
Check the GPU stack at the OS level:
```sh
talosctl get extensions                          # amd-ucode, nvidia-open-gpu-kernel-modules, nvidia-container-toolkit
talosctl read /proc/driver/nvidia/version        # driver loaded
talosctl dmesg | grep -i nvidia                  # module load messages, no errors
```

## 4. Expose the GPU to Kubernetes

The OS already provides the driver and the runtime. The GPU Operator adds only the Kubernetes side: the device plugin
(`nvidia.com/gpu`), node feature labels and DCGM metrics. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#2-gpu-responsibility-split).

```sh
kubectl apply -f k8s/runtimeclass.yaml

helm repo add nvidia https://helm.ngc.nvidia.com/nvidia && helm repo update
kubectl create namespace gpu-operator
kubectl label --overwrite ns gpu-operator pod-security.kubernetes.io/enforce=privileged
helm install gpu-operator nvidia/gpu-operator -n gpu-operator \
  --set driver.enabled=false \
  --set toolkit.enabled=false \
  --set operator.defaultRuntime=containerd \
  --set 'validator.driver.env[0].name=DISABLE_DEV_CHAR_SYMLINK_CREATION' \
  --set-string 'validator.driver.env[0].value=true'

kubectl -n gpu-operator get pods -w
kubectl get node talos-gpu-01 -o jsonpath='{.status.allocatable.nvidia\.com/gpu}'   # expect 1
```
Pin `--version` to a chart release once you have a working install.

**Fallback.** If the operator's validators fail on Talos's read-only root, use only the device plugin. It covers the same
scheduling need, without DCGM:
```sh
helm repo add nvdp https://nvidia.github.io/k8s-device-plugin && helm repo update
helm install nvdp nvdp/nvidia-device-plugin -n kube-system --set runtimeClassName=nvidia
```

## 5. Acceptance test

```sh
kubectl apply -f k8s/gpu-test-pod.yaml
kubectl wait --for=jsonpath='{.status.phase}'=Succeeded pod/gpu-test --timeout=5m
kubectl logs gpu-test        # nvidia-smi table: RTX 2070 SUPER, 8192 MiB
kubectl delete -f k8s/gpu-test-pod.yaml
```
This one pod tests the whole stack: scheduler, device plugin, RuntimeClass, container toolkit, kernel modules and the GPU.

## 6. Storage and inference

```sh
kubectl apply -f https://raw.githubusercontent.com/rancher/local-path-provisioner/v0.0.32/deploy/local-path-storage.yaml
kubectl label --overwrite ns local-path-storage pod-security.kubernetes.io/enforce=privileged
kubectl -n local-path-storage patch configmap local-path-config --patch-file k8s/local-path-config.patch.yaml

helm repo add otwld https://helm.otwld.com/ && helm repo update
helm install ollama otwld/ollama -n ai --create-namespace -f k8s/ollama-values.yaml
kubectl -n ai rollout status deploy/ollama
```
Create a CPU-only embedding model, so RAG ingestion never takes VRAM from the LLM:
```sh
kubectl -n ai exec deploy/ollama -- sh -c \
  'printf "FROM nomic-embed-text\nPARAMETER num_gpu 0\n" > /tmp/Modelfile && ollama create nomic-embed-cpu -f /tmp/Modelfile'
```
Check placement and VRAM use:
```sh
kubectl -n ai port-forward svc/ollama 11434:11434 &
curl -s localhost:11434/api/generate -d '{"model":"qwen3:8b","prompt":"hi","stream":false}' >/dev/null
curl -s localhost:11434/api/embed -d '{"model":"nomic-embed-cpu","input":"hi"}' >/dev/null
kubectl -n ai exec deploy/ollama -- ollama ps    # qwen3:8b -> 100% GPU, nomic-embed-cpu -> 100% CPU
```

### Exposing the API

Ollama has no authentication. The chart is set to `ClusterIP`. To reach it from other LAN devices, choose one of these deliberately:
* `kubectl port-forward` from the admin client (no exposure; the default),
* an Ingress or Gateway with authentication in front of it,
* `service.type=NodePort` only on a trusted, segmented network.

## Model sizing (8 GB Turing)

Summary. The derivation is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#4-vram-budget).

| Use | Model | Quant | Context | Estimated VRAM |
|---|---|---|---|---|
| General / reasoning | Qwen3-8B | Q4_K_M | 16K | ~7.1 GB |
| Fast / long context | Qwen3-4B-Instruct-2507 | Q8_0 | 32K | ~7.5 GB (tight; use 24K for margin) |
| Code / manifests | Qwen2.5-Coder-7B | Q4_K_M | 16K | ~5.8 GB |
| Embeddings | nomic-embed-text | F16 | n/a | 0 (CPU) |

Out of scope on this hardware: 12B+ dense models, and MoE models such as gpt-oss-20b or Qwen3-30B-A3B. They need CPU offload, and
16 GB of system RAM is too little.

## Hybrid mode (no spare disk)

No free disk for bare-metal Talos yet? Run the cluster in a Hyper-V VM and inference on the Windows host's GPU with
Ollama for Windows. You lose the in-cluster GPU path (GPU Operator, RuntimeClass) until you move to bare metal, but
everything else, including the demo, runs, and Windows stays usable.

```
 Windows host ── Ollama for Windows ── RTX GPU (qwen3 4B: 100% GPU; nomic-embed-text: 100% CPU)
      │ :11434, firewall: VM IP only
 Hyper-V VM ── Talos (single node, no GPU) ── simulator, Postgres/pgvector, storage
```

1. **Boot media.** A plain Talos image is enough for the VM (no NVIDIA extensions):
   `https://factory.talos.dev/image/376567988ad370138ad8b2698212367b8edcb69b5fd68c80be1f2ec7d603b4ba/v1.11.3/metal-amd64.iso`
   (the "no customization" schematic).
2. **Create the VM** from an Administrator PowerShell. Static memory, Secure Boot off, attached to an external switch:
   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts\hyperv\New-TalosVm.ps1 -IsoPath C:\path\to\metal-amd64.iso
   ```
3. **Install and bootstrap** with `patches/hyperv-vm.yaml` (VM IP `192.168.1.21` by default), exactly like steps 2–3
   above, using the maintenance IP shown on the VM console:
   ```sh
   talosctl gen config talos-vm https://192.168.1.21:6443 --config-patch @patches/hyperv-vm.yaml \
     --install-image factory.talos.dev/metal-installer/376567988ad370138ad8b2698212367b8edcb69b5fd68c80be1f2ec7d603b4ba:v1.11.3 \
     --output-dir _out-vm
   talosctl apply-config --insecure -n <maintenance-ip> --file _out-vm/controlplane.yaml
   ```
   Then `talosctl bootstrap`, `talosctl kubeconfig`, and the storage part of step 6. Skip steps 4–5 (no GPU in the VM).
4. **Ollama on Windows.** Set these user environment variables, then start Ollama:
   `OLLAMA_HOST=0.0.0.0:11434`, `OLLAMA_FLASH_ATTENTION=1`, `OLLAMA_KV_CACHE_TYPE=q8_0`, `OLLAMA_CONTEXT_LENGTH=8192`,
   `OLLAMA_NUM_PARALLEL=1`, `OLLAMA_MAX_LOADED_MODELS=2`, `OLLAMA_KEEP_ALIVE=30m`. Pull
   `qwen3:4b-instruct-2507-q4_K_M` and `nomic-embed-text`.
   * Binding to `0.0.0.0` exposes an API without authentication. Keep only the script's rule (VM IP only), and disable
     any broader `ollama.exe` allow rules Windows created: `Disable-NetFirewallRule -DisplayName 'ollama.exe'`.
   * Use the 4B model: the desktop also uses VRAM, so Qwen3-8B with 8K context does not fit comfortably.
5. **Deploy the demo** with the
   [`external-ollama` overlay](examples/ub-transit-ai-dispatch/overlays/external-ollama/kustomization.yaml), with
   `OLLAMA_URL` set to the host's LAN IP (reserve it on your router).

Measured on the reference build (RTX 2070 SUPER, desktop running): a warm dispatch decision takes about 2.5 s, at about
92 tokens/s of output. The first call after Ollama starts took 146 s (model load plus CUDA start-up), hence the longer
timeout in the overlay.

## Upgrades

* **Talos or the NVIDIA driver:** edit `schematic.yaml` if needed, get the new id, then
  `talosctl upgrade --image factory.talos.dev/metal-installer/<id>:<talos-version>`. The driver is part of the OS image, so Helm
  never changes it.
* **Kubernetes:** `talosctl upgrade-k8s --to <version>`.
* **GPU Operator / Ollama:** `helm upgrade` with the same flags or values.

## Troubleshooting

| Symptom | Check |
|---|---|
| `nvidia.com/gpu` is missing on the node | `talosctl get extensions`; `talosctl dmesg \| grep -i nvidia`; device plugin pod logs in `gpu-operator` |
| Pod error `no runtime for "nvidia"` | `k8s/runtimeclass.yaml` applied? Is the toolkit extension in the image? |
| GPU Operator validator in CrashLoop | Use the device-plugin fallback in step 4 |
| `ollama ps` shows a CPU/GPU split for the LLM | Context or KV cache too large: lower `OLLAMA_CONTEXT_LENGTH` or use a smaller quant |
| Install went to the wrong disk | Prevented by `type: nvme`. If you have several NVMe drives, select by `model` or `serial` |

## License

[Apache License 2.0](LICENSE).

Third-party components installed by these instructions keep their own licenses. That includes Talos Linux, the NVIDIA drivers
and GPU Operator, Ollama, and every model you pull (for example, Qwen and Nomic). Check each model's license before you use it
commercially.
