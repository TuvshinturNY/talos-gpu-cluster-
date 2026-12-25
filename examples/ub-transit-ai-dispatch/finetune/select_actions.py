"""Keep only decisions where a standby bus or a move was available, and repeat those where the judge used one.

    python select_actions.py labels.jsonl train.jsonl train-actions.jsonl

Standby releases and moves are rare in the judge's labels (about 19%), so a model trained on all of them learns to
answer "none" almost always. The two input files come from the same `eval --variants judge` run, line by line.
"""

import json
import sys

REPEAT = 2


def acts(c):
    return c["standby"] != "NONE" or c["move"] != "NONE"


labels, chats, out = sys.argv[1:4]
kept = used = written = 0
with open(labels, encoding="utf-8") as fl, open(chats, encoding="utf-8") as fc, open(
    out, "w", encoding="utf-8", newline="\n"
) as fo:
    for a, b in zip(fl, fc, strict=True):
        label = json.loads(a)
        assert json.loads(b)["seed"] == label["seed"]
        if not any(acts(c) for c, _ in label["costs"]):
            continue
        n = REPEAT if acts(label["best"]) else 1
        kept, used, written = kept + 1, used + (n > 1), written + n
        fo.write(b * n)
print(f"{kept} decisions kept, judge acted in {used}, {written} training rows")
