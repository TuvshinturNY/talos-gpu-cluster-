"""Does JSON-schema enforcement explain the writing-speed gap? Same prompts, with and without `format`."""
import json, statistics as st, urllib.request
rows = [json.loads(l) for l in open("dev/cpu/train.jsonl", encoding="utf-8")][::18][:20]
schema = {"type": "object", "properties": {
    "hold": {"type": "integer", "enum": [60, 70, 80, 90]}, "max": {"type": "integer", "enum": [60, 90, 120, 180]},
    "mins": {"type": "integer", "enum": [5, 10, 15]}, "move": {"type": "string", "enum": ["NONE", "SHORT_TURN", "EXPRESS"]},
    "regime": {"type": "string", "enum": ["normal", "jam", "recovery"]},
    "standby": {"type": "string", "enum": ["NONE", "TAVAN_SHAR", "OFFICERS_PALACE"]}},
    "required": ["regime", "hold", "max", "standby", "move", "mins"]}
def ask(model, msgs, fmt):
    body = {"model": model, "stream": False, "think": False, "messages": msgs, "options": {"temperature": 0, "num_predict": 64}}
    if fmt: body["format"] = schema
    r = urllib.request.Request("http://127.0.0.1:11434/api/chat", json.dumps(body).encode(), {"Content-Type": "application/json"})
    return json.load(urllib.request.urlopen(r, timeout=300))
out = {}
for m in ["dispatch-ft-v3", "qwen3-1.7b-base", "qwen3:4b-instruct-2507-q4_K_M"]:
    ask(m, rows[0]["messages"][:2], True)
    for fmt in (True, False):
        rs = [ask(m, r["messages"][:2], fmt) for r in rows]
        v = [r["eval_duration"] / 1e6 / r["eval_count"] for r in rs]
        out[f"{m} format={fmt}"] = round(st.median(v), 2)
        print(m, "format" if fmt else "free", "median ms/token %.2f" % st.median(v), "| tokens", st.median([r["eval_count"] for r in rs]), "| sample:", rs[1]["message"]["content"][:90].replace("\n", "\\n"))
json.dump(out, open("format_timing.json", "w"), indent=1)
