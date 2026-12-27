"""Draw the poster figures from metrics.json (standard library only). Called by build.py."""

import re
from html import escape
from pathlib import Path

HERE = Path(__file__).parent
FONT = "Segoe UI, Helvetica, Arial, sans-serif"
INK, INK2, GRID, SURFACE = "#191919", "#5c5c5c", "#d9d9d9", "#ffffff"
BLUE, GRAY = "#257de0", "#8a8a8a"

# (key in metrics.json, label, second line, colour, hollow marker)
ROWS = [
    ("J judge (rollouts)", "Judge", "offline search, not live", GRAY, True),
    ("fine-tuned 1.7B", "Fine-tuned Qwen3-1.7B", "this work", BLUE, False),
    ("untouched 1.7B", "Untouched Qwen3-1.7B", "same size and format", GRAY, False),
    ("untouched 4B", "Untouched Qwen3-4B", "4-bit", GRAY, False),
    ("B tuned rules", "Re-tuned rules", "control, no model", GRAY, False),
    ("K constant answer", "Constant answer", "control, no model", GRAY, False),
]
PANELS = [
    ("lost_passenger_min", "Passenger-minutes lost", "primary measure", 0, True),
    ("peak_wait_min", "Peak wait", "minutes", 1, True),
    ("mean_wait_min", "Mean wait", "minutes", 2, True),
    ("delivered", "Riders delivered", "riders per run", 0, False),
]


TR = {}  # English -> translation for every fixed word in a chart; empty when drawing in English


def tr(s):
    """Translate a chart text. A missing translation stops the build, so no English is left behind by accident."""
    if not TR or not re.search("[A-Za-z]", s) or re.search("[А-Яа-яӨөҮү]", s):
        return s
    return TR[s]


class Svg:
    def __init__(self, w, h, title, desc):
        self.w, self.h = w, h
        self.p = [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" '
            f'font-family="{FONT}" role="img"><title>{escape(title)}</title><desc>{escape(tr(desc))}</desc>',
            f'<rect width="{w}" height="{h}" fill="{SURFACE}"/>',
        ]

    def text(self, x, y, s, size=16, fill=INK, anchor="start", weight=400, halo=False):
        s = tr(s)
        h = f' stroke="{SURFACE}" stroke-width="5" paint-order="stroke" stroke-linejoin="round"' if halo else ""
        self.p.append(f'<text x="{x:.1f}" y="{y:.1f}"{h} font-size="{size}" fill="{fill}" text-anchor="{anchor}" '
                      f'font-weight="{weight}">{escape(s)}</text>')

    def line(self, x1, y1, x2, y2, stroke=GRID, w=1.0, extra=""):
        self.p.append(f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{stroke}" '
                      f'stroke-width="{w}" {extra}/>')

    def raw(self, s):
        self.p.append(s)

    def save(self, name):
        (HERE / name).parent.mkdir(exist_ok=True, parents=True)
        (HERE / name).write_text("\n".join(self.p + ["</svg>\n"]), encoding="utf-8", newline="\n")


def signed(v, dec):
    s = f"{abs(v):,.{dec}f}"
    return s if float(s.replace(",", "")) == 0 else ("+" if v > 0 else "−") + s


def nice_step(span):
    for s in (0.1, 0.2, 0.5, 1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000):
        if span / s <= 5:
            return s
    return 5000


def hero(test, headline, filename, days, closing):
    W, H, left, top, rh = 1680, 832, 250, 218, 78
    pw, gap = 268, 22
    bottom = top + rh * len(ROWS)
    n, first, last = len(test["seeds"]), test["seeds"][0], test["seeds"][-1]
    s = Svg(W, H, headline, "Difference from the rules with 95% confidence intervals. Simulated stress test.")
    s.text(40, 52, headline, 30, weight=600)
    s.text(40, 86, f"Simulated stress test, not live Ulaanbaatar data. Difference from hand-written rules on {n} {days} "
           f"(seeds {first}–{last}).", 18, INK2)
    for r, (_, name, sub, _, _) in enumerate(ROWS):
        y = top + rh * r + rh / 2
        if r:
            s.line(40, top + rh * r, W - 40, top + rh * r)
        s.text(40, y - 2, name, 17, weight=600 if sub == "this work" else 400)
        s.text(40, y + 18, sub, 14, INK2)
    for c, (key, title, unit, dec, lower) in enumerate(PANELS):
        x0 = left + c * (pw + gap)
        x1 = x0 + pw - 74  # the last 74 px hold win-tie-loss
        s.text(x0, 142, title, 18, weight=600)
        s.text(x0, 163, unit, 14, INK2)
        s.text(x0, 186, "← better than rules" if lower else "better than rules →", 14, INK2)
        s.text(x0 + pw, 186, "W–T–L", 14, INK2, "end")
        cells = [(test["methods"][k]["vs_rules"][key], col, hol) for k, _, _, col, hol in ROWS]
        lo = min([0] + [m["diff_ci"][1] for m, _, _ in cells])
        hi = max([0] + [m["diff_ci"][2] for m, _, _ in cells])
        pad = (hi - lo) * 0.09
        lo, hi = lo - pad, hi + pad
        X = lambda v: x0 + (v - lo) / (hi - lo) * (x1 - x0)
        step = nice_step(hi - lo)
        t = -int(-lo // step) * step
        while t <= hi:
            if abs(t) > 1e-9:
                s.line(X(t), top, X(t), bottom)
                s.text(X(t), bottom + 20, signed(t, 1 if step < 1 else 0), 13, INK2, "middle")
            t = round(t + step, 6)
        s.line(X(0), top - 6, X(0), bottom + 6, INK, 1.5)
        s.text(X(0), bottom + 38, "rules", 14, INK, "middle", 600)
        for r, (m, col, hollow) in enumerate(cells):
            y = top + rh * r + rh / 2 + 8
            d, a, b = m["diff_ci"]
            w, tie, l = m["win_tie_loss"]
            s.raw(f"<g><title>{signed(d, dec)} [{signed(a, dec)}, {signed(b, dec)}], {tr('wins')} {w}, {tr('ties')} {tie}, {tr('losses')} {l}</title>")
            s.line(X(a), y, X(b), y, col, 3, 'stroke-linecap="round"')
            s.raw(f'<circle cx="{X(d):.1f}" cy="{y:.1f}" r="6.5" fill="{SURFACE if hollow else col}" '
                  f'stroke="{col if hollow else SURFACE}" stroke-width="{3 if hollow else 2}"/></g>')
            s.text(min(max(X(d), x0 + 24), x1 - 18), y - 14, signed(d, dec), 15, INK, "middle", 600 if col == BLUE else 400, True)
            s.text(x0 + pw, y + 5, f"{w}–{tie}–{l}", 14, INK2, "end")
    x0 = left + 4 * (pw + gap) + 8
    x1 = W - 96
    s.text(x0, 142, "Time per decision", 18, weight=600)
    s.text(x0, 163, "median milliseconds", 14, INK2)
    lat = {k: test["methods"][k]["latency"] for k, *_ in ROWS}
    top_ms = max(v["p50_ms"] for v in lat.values() if v)
    for r, (k, _, _, col, _) in enumerate(ROWS):
        y = top + rh * r + rh / 2 + 8
        if lat[k]:
            ms = lat[k]["p50_ms"]
            wd = (x1 - x0) * ms / top_ms
            s.raw(f'<path d="M{x0} {y - 9}h{wd - 4:.1f}a4 4 0 0 1 4 4v10a4 4 0 0 1 -4 4h{-(wd - 4):.1f}z" fill="{col}"/>')
            s.text(x0 + wd + 8, y + 5, f"{ms:,}", 16, INK, weight=600 if col == BLUE else 400)
        else:
            s.text(x0 + 12, y + 5, "offline step" if k.startswith("J") else "no model", 15, INK2)
    s.line(x0, top, x0, bottom, INK, 1.5)
    foot = bottom + 72
    s.text(40, foot, "Dot: mean difference. Line: 95% confidence interval (paired bootstrap); if it crosses the rules line, the test "
           "cannot tell the two apart. W–T–L: days won, tied and lost against the rules.", 15, INK2)
    s.text(40, foot + 24, "The judge plays every option to the end of the simulated day before choosing, so it is an offline teacher and "
           "not a speed rival. Models timed on one RTX 2070 SUPER with nothing else running.", 15, INK2)
    s.text(40, foot + 48, closing, 15, INK, weight=600)
    s.save(filename)


def pipeline(facts):
    W, H = 1680, 560
    s = Svg(W, H, "From rules to judge to a small constrained model",
            "Three boxes: rule baseline, offline judge, constrained fine-tuned model. Simulated stress test.")
    s.text(40, 52, "Rules set the bar, a judge makes the labels, a small model learns them", 28, weight=600)
    s.text(40, 86, "Simulated stress test: every day, passenger and traffic jam below is synthetic.", 18, INK2)
    bw, gap, y0, bh = 480, 80, 120, 372
    for i, (title, sub, lines, col) in enumerate(facts):
        x = 40 + i * (bw + gap)
        s.raw(f'<rect x="{x}" y="{y0}" width="{bw}" height="{bh}" rx="10" fill="{SURFACE}" stroke="{col}" stroke-width="2.5"/>')
        s.text(x + 26, y0 + 44, title, 23, weight=600)
        s.text(x + 26, y0 + 72, sub, 16, INK2)
        s.line(x + 26, y0 + 90, x + bw - 26, y0 + 90)
        for j, t in enumerate(lines):
            s.text(x + 26, y0 + 122 + j * 30, t, 17)
        if i < 2:
            ax, ay = x + bw + 10, y0 + bh / 2
            s.line(ax, ay, ax + gap - 28, ay, INK, 2.5)
            s.raw(f'<path d="M{ax + gap - 30} {ay - 8}l14 8l-14 8z" fill="{INK}"/>')
            s.text(x + bw + gap / 2, ay - 18, ["bar to", "labels"][i], 15, INK2, "middle")
            if i == 0:
                s.text(x + bw + gap / 2, ay + 30, "beat", 15, INK2, "middle")
    s.text(40, H - 28, "All three run on one PC: RTX 2070 SUPER (8 GB), 16 GB RAM, Windows 11.", 15, INK2)
    s.save("pipeline.svg")


def narrow(data, filename, title):
    """The hero chart for phones: one column, labels above each line. Two of the four measures, plus time."""
    W, rh, x0, x1 = 400, 54, 16, 384
    panels = [p for p in PANELS if p[0] in ("lost_passenger_min", "peak_wait_min")]
    lat = [(n, c, data["methods"][k]["latency"]) for k, n, _, c, _ in ROWS if data["methods"][k]["latency"]]
    head, foot = 62, 54
    ph = head + rh * len(ROWS) + foot
    H = 30 + ph * len(panels) + head + 40 * len(lat) + 6
    s = Svg(W, H, title, "Difference from the rules with 95% confidence intervals. Simulated stress test.")
    s.text(x0, 20, "Simulated stress test, not live city data", 13, INK2)
    for p, (key, name, unit, dec, _) in enumerate(panels):
        y0 = 30 + ph * p
        s.text(x0, y0 + 24, name, 18, weight=600)
        s.text(x0, y0 + 44, "\u2190 better than rules", 13, INK2)
        s.text(x1, y0 + 44, "won\u2013tied\u2013lost", 13, INK2, "end")
        cells = [(data["methods"][k]["vs_rules"][key], n, col, hol) for k, n, _, col, hol in ROWS]
        lo = min([0] + [m["diff_ci"][1] for m, *_ in cells])
        hi = max([0] + [m["diff_ci"][2] for m, *_ in cells])
        pad = (hi - lo) * 0.04
        lo, hi = lo - pad, hi + pad
        X = lambda v: x0 + (v - lo) / (hi - lo) * (x1 - x0)
        top, bottom = y0 + head, y0 + head + rh * len(ROWS)
        s.line(X(0), top - 4, X(0), bottom + 4, INK, 1.5)
        s.text(min(max(X(0), x0 + 14), x1 - 14), bottom + 20, "rules", 13, INK, "middle", 600)
        for r, (m, n, col, hollow) in enumerate(cells):
            y = top + rh * r
            d, a, b = m["diff_ci"]
            bold = 600 if col == BLUE else 400
            s.text(x0, y + 17, n, 14, weight=bold, halo=True)
            s.text(x1 - 76, y + 17, signed(d, dec), 14, INK, "end", bold, True)
            s.text(x1, y + 17, "\u2013".join(map(str, m["win_tie_loss"])), 14, INK2, "end", 400, True)
            s.line(X(a), y + 34, X(b), y + 34, col, 3, 'stroke-linecap="round"')
            s.raw(f'<circle cx="{X(d):.1f}" cy="{y + 34}" r="6" fill="{SURFACE if hollow else col}" '
                  f'stroke="{col if hollow else SURFACE}" stroke-width="{3 if hollow else 2}"/>')
    y0 = 30 + ph * len(panels)
    s.text(x0, y0 + 24, "Time per decision", 18, weight=600)
    s.text(x0, y0 + 44, "median milliseconds; the judge is an offline step", 13, INK2)
    most = max(v["p50_ms"] for _, _, v in lat)
    for r, (n, col, v) in enumerate(lat):
        y = y0 + head + 40 * r
        s.text(x0, y + 12, n, 14, weight=600 if col == BLUE else 400)
        wd = 300 * v["p50_ms"] / most
        s.raw(f'<path d="M{x0} {y + 18}h{wd - 4:.1f}a4 4 0 0 1 4 4v4a4 4 0 0 1 -4 4h{-(wd - 4):.1f}z" fill="{col}"/>')
        s.text(x0 + wd + 8, y + 29, f"{v['p50_ms']:,}", 14, weight=600 if col == BLUE else 400)
    s.save(filename)


def preview(lines, filename):
    """1200x630 image shown when the page is shared."""
    s = Svg(1200, 630, lines["title"][0], "Link preview. Simulated stress test.")
    s.raw('<rect width="1200" height="630" fill="#e9eff3"/>')
    for i, t in enumerate(lines["title"]):
        s.text(70, 130 + 74 * i, t, 60, "#12212e", weight=700)
    for i, (label, val) in enumerate(lines["facts"]):
        y = 400 + 52 * i
        s.text(70, y, label, 29, "#12212e")
        s.text(1130, y, val, 29, "#12212e", "end", 700)
        s.line(70, y + 16, 1130, y + 16, "#b9c7d1", 1.5)
    s.text(70, 590, "Simulated stress test, not live Ulaanbaatar data", 26, "#3d5162")
    s.save(filename)
