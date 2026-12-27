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


def value(metrics, token, words=None):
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
    if kind == "table":
        return table(metrics, *a, words=words)
    if kind == "stress":
        return stress(metrics, words)
    if kind == "route":
        return route_strip(bool(words))
    raise ValueError(token)


def table(metrics, set_, kind, words=None):
    """Rows of the results table: each method against the rules, or the fine-tuned model against each method."""
    order = ["ft", "base17", "base4b", "tuned", "constant", "judge"] if kind == "rules" else [
        "base17", "base4b", "tuned", "constant", "judge"]
    label = {"ft": "Fine-tuned 1.7B", "base17": "Untouched 1.7B", "base4b": "Untouched 4B", "tuned": "Re-tuned rules",
             "constant": "Constant answer", "judge": "Judge (offline)"}
    rows = []
    for k in order:
        cells = []
        for metric in DEC:
            if kind == "rules":
                m, dec = metrics[set_]["methods"][NAMES[k]]["vs_rules"][DEC[metric][0]], DEC[metric][1]
            else:
                m, dec = lookup(metrics, set_, "ft", k, metric)
            d, lo, hi = (fig.signed(v, dec) for v in m["diff_ci"])
            cells.append(f"<td><b>{d}</b> [{lo}, {hi}]<br>{'\u2013'.join(map(str, m['win_tie_loss']))}</td>")
        rows.append(f"<tr{' class=\"us\"' if k == 'ft' else ''}><th scope=\"row\">{(words or {}).get(label[k], label[k])}</th>{''.join(cells)}</tr>")
    return "\n".join(rows)


CONDITIONS = {  # folder in results/2026-12-27-robustness -> row label
    "baseline": "No change", "slow": "Slower traffic (14.4 km/h, not 21.6)", "busy": "30% more passengers",
    "fewer-buses": "12 buses, not 16", "no-spares": "No spare buses",
}


def verdict(m):
    """In words, for measures where lower is better. Only an interval that excludes zero earns better or worse."""
    _, lo, hi = m["diff_ci"]
    return "Better" if hi < 0 else "Worse" if lo > 0 else "Too close to call"


def stress(metrics, words=None):
    """One row per changed assumption: the fine-tuned model against the untouched one and against the rules."""
    say = lambda s: (words or {}).get(s, s)
    rows = []
    for key, label in CONDITIONS.items():
        focus = metrics["robustness"][key]["focus"]["vs"]
        cells = []
        for ref, metric in (("base17", "lost"), ("rules", "lost"), ("rules", "peak")):
            m, dec = focus[NAMES[ref]][DEC[metric][0]], DEC[metric][1]
            d, lo, hi = (fig.signed(v, dec) for v in m["diff_ci"])
            cells.append(f"<td><b>{say(verdict(m))}</b><br>{d} [{lo}, {hi}]<br>{'\u2013'.join(map(str, m['win_tie_loss']))}</td>")
        rows.append(f'<tr><th scope="row">{say(label)}</th>{"".join(cells)}</tr>')
    return "\n".join(rows)


def route_strip(mongolian=False):
    """The real road and stops from the simulator source, drawn to scale. Stops are placed by percentage."""
    src = HERE.parent / "simulator" / "src"
    num = r"(-?\d+\.\d+)"
    road = [(float(a), float(b)) for a, b in re.findall(rf"\({num},\s*{num}\)", (src / "route.rs").read_text(encoding="utf-8"))]
    stops = [((mn if mongolian else en), float(a), float(b)) for en, mn, a, b in re.findall(
        rf'stop\("[A-Z0-9_]+",\s*"([^"]+)",\s*"([^"]+)",\s*{num},\s*{num}', (src / "corridor.rs").read_text(encoding="utf-8"))]
    assert len(road) > 200 and len(stops) == 8, (len(road), len(stops))
    west, east = min(p[1] for p in road), max(p[1] for p in road)
    south, north = min(p[0] for p in road), max(p[0] for p in road)
    k = 1000 / (east - west)
    shrink = 0.6704  # cos(latitude): one degree north is longer than one degree east
    x, y = lambda lon: (lon - west) * k, lambda lat: (north - lat) * k / shrink
    h = y(south)
    line = " ".join(f"{x(b):.1f},{y(a):.1f}" for a, b in road)
    marks = "".join(f'<li style="left:{x(b) / 10:.2f}%;top:{100 * y(a) / h:.1f}%"><span>{n}</span></li>' for n, a, b in stops)
    return (f'<div class="route" style="aspect-ratio:1000/{h:.1f}"><svg viewBox="0 0 1000 {h:.1f}" preserveAspectRatio="none" '
            f'aria-hidden="true"><polyline points="{line}" vector-effect="non-scaling-stroke"/></svg><ol>{marks}</ol></div>')


def render(metrics, text, words=None):
    return re.sub(r"\{\{([^}]+)\}\}", lambda m: value(metrics, m[1], words), text)


def translated(page, mn):
    """The English page with every sentence swapped. Fails if a sentence changed in English but not here."""
    for en, text in mn["page"]:
        assert page.count(en) == 1, f"page.mn.json: found {page.count(en)} times in page.html: {en}"
        page = page.replace(en, text)
    for en, text in mn["repeated"].items():
        assert en in page, f"page.mn.json: not in page.html: {en}"
        page = page.replace(en, text)
    return page


def site(metrics, page, copy, folder, words=None):
    """One language of the results page: the page, its charts and the link preview."""
    fig.TR = words or {}
    fig.hero(metrics["test"], copy["headline"], f"{folder}/hero-chart.svg", "unseen synthetic days", copy["closing"])
    fig.hero(metrics["confirmation"], copy["confirm_headline"], f"{folder}/confirmation-chart.svg",
             "further unseen synthetic days", copy["confirm_closing"])
    fig.narrow(metrics["test"], f"{folder}/hero-narrow.svg", copy["headline"])
    fig.narrow(metrics["confirmation"], f"{folder}/confirmation-narrow.svg", copy["confirm_headline"])
    fig.preview(copy["preview"], f"{folder}/preview.svg")
    fig.TR = {}
    page = re.sub(r"\d+\u2013\d+\u2013\d+", r'<span class="nb">\g<0></span>', page)  # keep 18-0-2 on one line
    (HERE / folder / "index.html").write_text(page, encoding="utf-8", newline="\n")
    return [f"{folder}/{n}" for n in ("index.html", "hero-chart.svg", "confirmation-chart.svg", "hero-narrow.svg",
                                      "confirmation-narrow.svg", "preview.svg")]


def outputs(metrics):
    """Write everything; return the list of files."""
    t = lambda name: render(metrics, (HERE / "templates" / name).read_text(encoding="utf-8"))
    copy = json.loads(t("figures.json"))
    fig.hero(metrics["test"], copy["headline"], "hero-chart.svg", "unseen synthetic days", copy["closing"])
    fig.hero(metrics["confirmation"], copy["confirm_headline"], "confirmation-chart.svg", "further unseen synthetic days",
             copy["confirm_closing"])
    fig.pipeline([(b["title"], b["sub"], b["lines"], fig.BLUE if b.get("accent") else fig.GRAY) for b in copy["boxes"]])
    page = (HERE / "templates" / "page.html").read_text(encoding="utf-8")
    mn = json.loads((HERE / "templates" / "page.mn.json").read_text(encoding="utf-8"))
    files = site(metrics, render(metrics, page), copy, "site")
    files += site(metrics, render(metrics, translated(page, mn), mn["words"]),
                  json.loads(render(metrics, json.dumps(mn["figures"], ensure_ascii=False))), "site/mn", mn["words"])
    texts = sorted(p.name for p in (HERE / "templates").glob("*.md"))
    for name in texts:
        (HERE / name).write_text(t(name), encoding="utf-8", newline="\n")
    return ["hero-chart.svg", "confirmation-chart.svg", "pipeline.svg", *texts, *files]


if __name__ == "__main__":
    print("\n".join(outputs(json.loads((HERE / "metrics.json").read_text(encoding="utf-8")))))
