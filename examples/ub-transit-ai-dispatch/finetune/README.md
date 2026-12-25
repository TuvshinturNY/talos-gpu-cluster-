# Fine-tuning a small dispatcher on judge labels

This folder teaches Qwen3-1.7B to make the `policy-v3` decision the way the **judge** would. The judge plays every
option out to the end of the simulated day before choosing; the model answers in one short line. Labels, training and
evaluation are all a **simulated stress test**, not live Ulaanbaatar data ([DATA.md](../DATA.md)).

Result, in short: the fine-tuned model clearly beats the untouched models but not the hand-written rules. Numbers and
figures are in [`poster/`](../poster/abstract.md).

Everything runs on one PC with an RTX 2070 SUPER (8 GB, Turing) and 16 GB RAM. For exact versions and hashes see
[`poster/REPRODUCE.md`](../poster/REPRODUCE.md).

## 1. Make labels (CPU, about 40 minutes)

```powershell
cd ..\simulator
$env:JUDGE_FUTURES = "8"
cargo run --release -- eval --seeds 300 --first-seed 1001 --variants judge --scenario varied --out ..\finetune\data
cd ..\finetune
python select_actions.py data\labels.jsonl data\train.jsonl data\train-actions.jsonl
```

`select_actions.py` matters. Standby releases and moves are only 19% of the labels; trained on everything, the model
almost always answered "none" and lost clearly to the rules.

## 2. Train (GPU, about 85 minutes)

```powershell
python -m venv .venv
.venv\Scripts\pip install torch==2.6.0 --index-url https://download.pytorch.org/whl/cu124
.venv\Scripts\pip install transformers==5.27.1 peft==0.22.0 accelerate==1.16.0
ollama stop qwen3:4b-instruct-2507-q4_K_M   # free the GPU, and keep other clients from reloading it
.venv\Scripts\python train_lora.py --data data\train-actions.jsonl --out merged
```

Settings for 8 GB Turing: LoRA rank 16 on all projections, fp16 base with fp32 adapters (no bf16 on Turing), gradient
checkpointing, loss on the answer tokens only. Whole scenarios are held out for the accuracy check.

## 3. Convert, import and evaluate

Ollama on Windows could not import the safetensors directly (`MLX runtime is not available`), so convert to GGUF with
llama.cpp first:

```powershell
.venv\Scripts\pip install gguf sentencepiece
python <llama.cpp>\convert_hf_to_gguf.py merged --outtype q8_0 --outfile dispatch-ft-q8_0.gguf
ollama create dispatch-ft -f Modelfile
cd ..\simulator
$env:OLLAMA_URL = "http://127.0.0.1:11434"; $env:LLM_MODEL = "dispatch-ft"
cargo run --release -- eval --seeds 20 --first-seed 201 --variants b,policy-v3 --scenario varied --out ..\results\my-run
```

The Modelfile template matches the training format exactly: ChatML with an empty think block. `analyze.py` turns the
evaluation runs into paired differences with confidence intervals.
