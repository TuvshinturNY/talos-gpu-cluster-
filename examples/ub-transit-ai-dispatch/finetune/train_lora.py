"""LoRA fine-tune of a small Qwen3 model on judge labels, on one 8 GB Turing GPU.

Input: train.jsonl from `ub-transit-sim eval --variants judge` (chat messages: system, user, assistant).
Output: a merged fp16 model directory, to convert to GGUF for Ollama (see README.md).

Design choices for an RTX 2070 SUPER (8 GB, Turing, no bf16):
* fp16 base weights, LoRA adapters in fp32, autocast + GradScaler. No 4-bit needed for 1.7B.
* Gradient checkpointing: prompts are ~900 tokens, the answer ~30.
* Loss on the answer tokens only. The prompt is the exact text Ollama renders for this model
  (ChatML with an empty think block), so training and serving see the same tokens.
"""

import argparse
import json
import math
import random
import time
from pathlib import Path

import torch
from peft import LoraConfig, get_peft_model
from transformers import AutoModelForCausalLM, AutoTokenizer


def render(messages):
    """ChatML as Ollama renders it with the Modelfile in this folder (thinking off)."""
    system, user, answer = (m["content"] for m in messages)
    prompt = (
        f"<|im_start|>system\n{system}<|im_end|>\n"
        f"<|im_start|>user\n{user}<|im_end|>\n"
        f"<|im_start|>assistant\n<think>\n\n</think>\n\n"
    )
    return prompt, answer + "<|im_end|>"


def load(path, tok, max_len):
    rows = []
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        prompt, target = render(row["messages"])
        p = tok(prompt, add_special_tokens=False)["input_ids"]
        t = tok(target, add_special_tokens=False)["input_ids"]
        if len(p) + len(t) > max_len:
            p = p[-(max_len - len(t)):]  # keep the end of the prompt (telemetry tail + assistant tag)
        rows.append((p + t, [-100] * len(p) + t, row["seed"]))
    return rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--model", default="Qwen/Qwen3-1.7B")
    ap.add_argument("--out", required=True)
    ap.add_argument("--epochs", type=float, default=1.0)
    ap.add_argument("--lr", type=float, default=2e-4)
    ap.add_argument("--rank", type=int, default=16)
    ap.add_argument("--grad-accum", type=int, default=8)
    ap.add_argument("--max-len", type=int, default=2048)
    ap.add_argument("--holdout", type=float, default=0.05)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--eval-n", type=int, default=60, help="held-out answers generated for the accuracy check")
    args = ap.parse_args()

    random.seed(args.seed)
    torch.manual_seed(args.seed)
    tok = AutoTokenizer.from_pretrained(args.model)
    rows = load(args.data, tok, args.max_len)
    # Hold out whole scenarios: decisions from one run resemble each other, so a random split would leak.
    seeds = sorted({r[2] for r in rows})
    random.shuffle(seeds)
    held = set(seeds[: max(1, int(len(seeds) * args.holdout))])
    random.shuffle(rows)
    hold = [r[:2] for r in rows if r[2] in held]
    train = [r[:2] for r in rows if r[2] not in held]
    print(f"held-out scenario seeds: {sorted(held)}")
    lens = sorted(len(r[0]) for r in rows)
    print(f"{len(train)} train / {len(hold)} held out; tokens p50 {lens[len(lens) // 2]}, max {lens[-1]}")

    model = AutoModelForCausalLM.from_pretrained(
        args.model, dtype=torch.float16, device_map={"": 0}, use_kernels=False  # no code fetched from the hub
    )
    model.gradient_checkpointing_enable(gradient_checkpointing_kwargs={"use_reentrant": False})
    model.enable_input_require_grads()
    model.config.use_cache = False
    lora = LoraConfig(
        r=args.rank,
        lora_alpha=2 * args.rank,
        lora_dropout=0.05,
        target_modules=["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"],
        task_type="CAUSAL_LM",
    )
    model = get_peft_model(model, lora)
    for p in model.parameters():  # trainable LoRA weights in fp32 for stable fp16 training
        if p.requires_grad:
            p.data = p.data.float()
    model.print_trainable_parameters()

    params = [p for p in model.parameters() if p.requires_grad]
    opt = torch.optim.AdamW(params, lr=args.lr, weight_decay=0.0)
    total = math.ceil(len(train) * args.epochs / args.grad_accum)
    warmup = max(1, total // 20)
    sched = torch.optim.lr_scheduler.LambdaLR(
        opt, lambda s: min(1.0, (s + 1) / warmup) * 0.5 * (1 + math.cos(math.pi * min(1.0, s / total)))
    )
    scaler = torch.amp.GradScaler("cuda")

    def step_loss(ids, labels):
        x = torch.tensor([ids], device="cuda")
        y = torch.tensor([labels], device="cuda")
        with torch.autocast("cuda", dtype=torch.float16):
            return model(input_ids=x, labels=y).loss

    @torch.no_grad()
    def evaluate():
        model.eval()
        losses, exact = [], 0
        for ids, labels in hold[: args.eval_n]:
            losses.append(step_loss(ids, labels).item())
            start = next(i for i, v in enumerate(labels) if v != -100)
            x = torch.tensor([ids[:start]], device="cuda")
            with torch.autocast("cuda", dtype=torch.float16):
                out = model.generate(x, max_new_tokens=len(ids) - start + 4, do_sample=False, use_cache=True)
            exact += tok.decode(out[0, start:], skip_special_tokens=True).strip() == tok.decode(
                ids[start:], skip_special_tokens=True
            ).strip()
        model.train()
        return sum(losses) / len(losses), exact / len(losses)

    print("before training: held-out loss %.3f, exact answers %.0f%%" % tuple(v * (100 if i else 1) for i, v in enumerate(evaluate())))
    model.train()
    steps = int(len(train) * args.epochs)
    t0, running = time.time(), 0.0
    for k in range(steps):
        ids, labels = train[k % len(train)]
        loss = step_loss(ids, labels) / args.grad_accum
        scaler.scale(loss).backward()
        running += loss.item()
        if (k + 1) % args.grad_accum == 0:
            scaler.unscale_(opt)
            torch.nn.utils.clip_grad_norm_(params, 1.0)
            scaler.step(opt)
            scaler.update()
            opt.zero_grad(set_to_none=True)
            sched.step()
            done = (k + 1) // args.grad_accum
            if done % 10 == 0 or done == total:
                rate = (time.time() - t0) / (k + 1)
                print(f"step {done}/{total} loss {running / 10:.3f} lr {sched.get_last_lr()[0]:.2e} "
                      f"({rate:.2f} s/example, {rate * (steps - k - 1) / 60:.0f} min left)", flush=True)
                running = 0.0
    loss, exact = evaluate()
    print(f"after training: held-out loss {loss:.3f}, exact answers {exact * 100:.0f}%")

    out = Path(args.out)
    model = model.merge_and_unload()
    model = model.half()
    model.save_pretrained(out, safe_serialization=True)
    tok.save_pretrained(out)
    print(f"merged fp16 model written to {out}")


if __name__ == "__main__":
    main()
