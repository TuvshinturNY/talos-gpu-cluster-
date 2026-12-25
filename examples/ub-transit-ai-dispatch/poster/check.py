"""Check that every published number matches metrics.json (standard library only).

    python check.py               # texts and figures against metrics.json
    python check.py --recompute   # also recompute metrics.json from ../results/2026-12-25-finetune
"""

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True
import build  # noqa: E402

RUNS = HERE.parent / "results" / "2026-12-25-finetune"
# Numbers a template may state directly because they describe the setup, not a result.
SETUP = {
    "1", "2", "3", "4", "8", "16", "20", "40", "80%", "95%", "1%", "2.2", "144", "300", "3,099", "5,633",
    "1.7", "11.7", "201", "220", "221", "260",
}
failed = []


def check(ok, what):
    print(("ok    " if ok else "FAIL  ") + what)
    if not ok:
        failed.append(what)


def recompute():
    py, an = [sys.executable, "-I"], str(HERE.parent / "finetune" / "analyze.py")
    out = {"note": "Simulated stress test. Synthetic traffic and passengers, not live Ulaanbaatar data."}
    llm = [("fine-tuned 1.7B", "ft"), ("untouched 1.7B", "base17"), ("untouched 4B", "base4b")]
    with tempfile.TemporaryDirectory() as tmp:
        def run(name, folder, models, *extra):
            f = Path(tmp) / f"{name}.json"
            args = [x for n, d in models for x in ("--llm", f"{n}={RUNS / folder / d}")]
            subprocess.run([*py, an, "--cpu", str(RUNS / folder / "cpu"), *args, *extra, "--out", str(f)], check=True,
                           stdout=subprocess.DEVNULL)
            out[name] = json.loads(f.read_text(encoding="utf-8"))
        agree = [x for n, d in llm for x in ("--agree", f"{n}={RUNS / 'agree' / d}")]
        run("test", "test", llm, *agree, "--focus", llm[0][0])
        run("confirmation", "confirm", llm, "--focus", llm[0][0])
        run("development", "dev", [("fine-tuned v2", "ft-v2"), ("fine-tuned v3 (chosen)", "ft-v3")])
    out["format_timing_ms_per_token"] = json.loads((RUNS / "format_timing.json").read_text(encoding="utf-8"))
    return out


metrics = json.loads((HERE / "metrics.json").read_text(encoding="utf-8"))
if "--recompute" in sys.argv:
    check(recompute() == metrics, "metrics.json equals a fresh computation from the raw runs")

# 1. Numbers typed by hand in the templates must be setup facts, never results.
for t in sorted((HERE / "templates").iterdir()):
    text = re.sub(r"\{\{[^}]+\}\}", " ", t.read_text(encoding="utf-8"))
    if t.suffix == ".html":  # visible text and descriptions, not styles, sizes or links
        shown = " ".join(re.findall(r'(?:content|alt|aria-label)="([^"]*)"', text.split("<body>")[1]))
        meta = " ".join(re.findall(r'<meta (?:name="description"|property="og:(?:title|description|image:alt)")[^>]*content="([^"]*)"', text))
        text = " ".join([meta, shown, re.sub(r"<[^>]+>", " ", text.split("<body>")[1])])
    text = re.sub(r"Qwen3|Apache 2\.0|^\d\. |\"\d\. |\d️⃣|q8_0", " ", text, flags=re.M)
    typed = set(re.findall(r"\d[\d,]*(?:\.\d+)?%?", text))
    typed = {n.rstrip(",") for n in typed}
    check(typed <= SETUP, f"{t.name}: hand-typed numbers are setup facts only {sorted(typed - SETUP) or ''}")

# 2. Everything on disk is exactly what the templates and metrics.json produce.
have = ["hero-chart.svg", "confirmation-chart.svg", "pipeline.svg", *sorted(p.name for p in (HERE / "templates").glob("*.md")),
        *(f"site/{n}" for n in ("index.html", "hero-chart.svg", "confirmation-chart.svg", "hero-narrow.svg",
                                "confirmation-narrow.svg", "preview.svg"))]
before = {n: (HERE / n).read_bytes().replace(b"\r\n", b"\n") for n in have}
build.outputs(metrics)
for n in have:
    check((HERE / n).read_bytes() == before[n], f"{n} matches metrics.json")

# 3. Independent read-back: every chart label is a value in metrics.json for its own row and panel.
for svg, key in (("hero-chart.svg", "test"), ("confirmation-chart.svg", "confirmation")):
    text = (HERE / svg).read_text(encoding="utf-8")
    got = re.findall(r"<title>(\S+) \[(\S+), (\S+)\], wins (\d+), ties (\d+), losses (\d+)</title>", text)
    want = []
    for m, *_, dec, _ in build.fig.PANELS:
        for row, *_ in build.fig.ROWS:
            v = metrics[key]["methods"][row]["vs_rules"][m]
            want.append((v["diff_ci"], v["win_tie_loss"], dec))
    num = lambda s: float(s.replace("−", "-").replace(",", ""))
    ok = len(got) == len(want) and all(
        all(abs(num(g[i]) - w[0][i]) <= 0.5 * 10 ** -w[2] + 1e-9 for i in range(3)) and list(map(int, g[3:])) == w[1]
        for g, w in zip(got, want)
    )
    check(ok, f"{svg}: {len(got)} plotted results read back and match")

# 4. Labels, length, hashes.
for n in have + ["REPRODUCE.md"]:
    check("simulated stress test" in (HERE / n).read_text(encoding="utf-8").lower(), f"{n} says 'simulated stress test'")
body = (HERE / "abstract.md").read_text(encoding="utf-8").split("## Abstract")[1].split("## Takeaways")[0]
check(len(body.split()) <= 120, f"abstract is {len(body.split())} words (limit 120)")
rep = (HERE / "REPRODUCE.md").read_text(encoding="utf-8")
known = {x.split()[0] for x in (RUNS / "hashes.txt").read_text(encoding="utf-8").splitlines() if x.strip()}
quoted = set(re.findall(r"\b[0-9a-f]{64}\b", rep))
check(bool(quoted) and quoted <= known, f"{len(quoted)} sha256 values in REPRODUCE.md are in hashes.txt")
for n in ("hero-chart", "confirmation-chart", "pipeline", "site/preview"):
    png = HERE / f"{n}.png"
    check(png.exists() and png.stat().st_size > 20_000, f"{n}.png exists")
print("ALL CHECKS PASSED" if not failed else f"{len(failed)} FAILED")
sys.exit(bool(failed))
