"""Build the poster figures and texts from metrics.json (standard library only).

    python build.py      # writes the three SVG figures and every text in templates/

Templates name results instead of typing them: {{ci:SET:METHOD:REFERENCE:METRIC}} becomes a difference with its 95%
interval, {{wtl:...}} wins-ties-losses, {{ms:METHOD}} the median time per decision. check.py verifies the outcome.
"""

import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import build_figures as fig  # noqa: E402

NAMES = {
    "ft": "fine-tuned 1.7B", "base17": "untouched 1.7B", "base4b": "untouched 4B", "rules": "B rules",
    "judge": "J judge (rollouts)", "tuned": "B tuned rules", "constant": "K constant answer",
}
DEC = {"lost": ("lost_passenger_min", 0), "peak": ("peak_wait_min", 1), "mean": ("mean_wait_min", 2), "riders": ("delivered", 0)}


def lookup(metrics, set_, method, ref, metric):
    s = metrics[set_]
    if ref in ("rules", "judge"):
        return s["methods"][NAMES[method]][f"vs_{ref}"][DEC[metric][0]], DEC[metric][1]
    assert s["focus"]["method"] == NAMES[method], "direct comparisons exist for the fine-tuned model only"
    return s["focus"]["vs"][NAMES[ref]][DEC[metric][0]], DEC[metric][1]


def value(metrics, token):
    kind, *a = token.split(":")
    if kind in ("ci", "wtl", "d"):
        m, dec = lookup(metrics, *a)
        if kind == "wtl":
            return "–".join(map(str, m["win_tie_loss"]))
        d, lo, hi = (fig.signed(v, dec) for v in m["diff_ci"])
        return d if kind == "d" else f"{d} [{lo}, {hi}]"
    test = metrics["test"]["methods"]
    if kind == "ms":
        return str(test[NAMES[a[0]]]["latency"]["p50_ms"])
    if kind == "ratio":
        return f"{test[NAMES[a[0]]]['latency']['p50_ms'] / test[NAMES[a[1]]]['latency']['p50_ms']:.1f}"
    if kind == "pct":
        return f"{100 * test[NAMES[a[0]]]['agreement'][a[1]]:.0f}%"
    raise ValueError(token)


def render(metrics, text):
    return re.sub(r"\{\{([^}]+)\}\}", lambda m: value(metrics, m[1]), text)


def outputs(metrics):
    """Write everything; return the list of files."""
    t = lambda name: render(metrics, (HERE / "templates" / name).read_text(encoding="utf-8"))
    copy = json.loads(t("figures.json"))
    fig.hero(metrics["test"], copy["headline"], "hero-chart.svg", "unseen synthetic days", copy["closing"])
    fig.hero(metrics["confirmation"], copy["confirm_headline"], "confirmation-chart.svg", "further unseen synthetic days",
             copy["confirm_closing"])
    fig.pipeline([(b["title"], b["sub"], b["lines"], fig.BLUE if b.get("accent") else fig.GRAY) for b in copy["boxes"]])
    texts = sorted(p.name for p in (HERE / "templates").glob("*.md"))
    for name in texts:
        (HERE / name).write_text(t(name), encoding="utf-8", newline="\n")
    return ["hero-chart.svg", "confirmation-chart.svg", "pipeline.svg", *texts]


if __name__ == "__main__":
    print("\n".join(outputs(json.loads((HERE / "metrics.json").read_text(encoding="utf-8")))))
