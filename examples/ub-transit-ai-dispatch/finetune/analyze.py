"""Paired comparison of dispatch methods from `ub-transit-sim eval` output (standard library only).

    python analyze.py --out metrics.json --cpu DIR --llm NAME=DIR [--llm NAME=DIR ...] [--agree NAME=DIR ...]

--cpu    eval run with variants b,judge,constant,... (no LLM)
--llm    eval run with variants b,policy-v3 for one model (nothing else running: latency is read from it)
--agree  the same run repeated with --diagnose, for agreement with the judge
Every method is compared with rules B, and with the judge, on the same seeds.
"""

import argparse
import json
import random
from pathlib import Path

METRICS = {  # key -> lower is better
    "lost_passenger_min": True,
    "peak_wait_min": True,
    "mean_wait_min": True,
    "delivered": False,
}


def runs(d):
    return json.loads((Path(d) / "runs.json").read_text(encoding="utf-8"))


def boot(diffs, n=10000, seed=7):
    rng, k = random.Random(seed), len(diffs)
    means = sorted(sum(rng.choices(diffs, k=k)) / k for _ in range(n))
    return [sum(diffs) / k, means[int(0.025 * n)], means[int(0.975 * n) - 1]]


def compare(a, b):
    """a vs b, paired by seed: mean difference with 95% CI, and wins/ties/losses."""
    assert sorted(a) == sorted(b), "runs cover different seeds"
    out = {}
    for m, lower in METRICS.items():
        d = [a[s][m] - b[s][m] for s in sorted(a)]
        good = [x < 0 if lower else x > 0 for x in d]
        ties = sum(abs(x) < 1e-9 for x in d)
        out[m] = {"diff_ci": boot(d), "win_tie_loss": [sum(good), ties, len(d) - ties - sum(good)]}
    return out


def pct(v, p):
    v = sorted(v)
    return v[round(p * (len(v) - 1))] if v else None


def agreement(rows):
    """Choices compared with the judge's, on the states this method itself visited."""
    keys = ("hold_target_pct", "max_hold_s", "standby", "move")
    ds = [d for r in rows for d in r["diagnoses"]]
    n = len(ds)
    const = {"hold_target_pct": 60, "max_hold_s": 60, "standby": "NONE", "move": "NONE"}
    acts = [d for d in ds if d["best"]["standby"] != "NONE" or d["best"]["move"] != "NONE"]
    return {
        "decisions": n,
        "exact_match": sum(all(d["chosen"][k] == d["best"][k] for k in keys) for d in ds) / n,
        "constant_answer_exact_match": sum(all(const[k] == d["best"][k] for k in keys) for d in ds) / n,
        "within_1pct_of_cheapest": sum(d["chosen_cost"] <= 1.01 * d["min_cost"] for d in ds) / n,
        "judge_used_standby_or_move": len(acts),
        "of_those_same_standby_and_move": sum(
            all(d["chosen"][k] == d["best"][k] for k in ("standby", "move")) for d in acts
        ),
        "mean_regret_passenger_min": sum(d["chosen_cost"] - d["min_cost"] for d in ds) / n,
        "distinct_answers": len({tuple(d["chosen"][k] for k in keys) for d in ds}),
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cpu", required=True)
    ap.add_argument("--llm", action="append", default=[])
    ap.add_argument("--agree", action="append", default=[])
    ap.add_argument("--focus", help="also compare this method directly with every other method")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()

    methods, latency, agree = {}, {}, {}
    for r in runs(a.cpu):
        methods.setdefault(r["variant"], {})[r["seed"]] = r
    rules, judge = methods["B rules"], methods.get("J judge (rollouts)")
    for spec in a.llm:
        name, d = spec.split("=", 1)
        rows = runs(d)
        for r in rows:
            if r["variant"] == "B rules":  # same program, same seeds: must be identical
                assert all(r[m] == rules[r["seed"]][m] for m in METRICS), f"rules differ in {d}"
        mine = [r for r in rows if r["variant"].startswith("C ")]
        methods[name] = {r["seed"]: r for r in mine}
        ms = [x for r in mine for x in r["latency_ms"]]
        latency[name] = {
            "calls": len(ms), "failed": sum(r["llm_failed"] for r in mine), "p50_ms": pct(ms, 0.5), "p95_ms": pct(ms, 0.95),
            "output_tokens_p50": pct([x for r in mine for x in r["output_tokens"]], 0.5),
            "read_ms_p50": pct([x for r in mine for x in r["prompt_ms"]], 0.5),
            "write_ms_p50": pct([x for r in mine for x in r["output_ms"]], 0.5),
        }
    for spec in a.agree:
        name, d = spec.split("=", 1)
        rows = [r for r in runs(d) if r["variant"].startswith("C ")]
        same = all(r[m] == methods[name][r["seed"]][m] for r in rows for m in METRICS)
        agree[name] = {**agreement(rows), "repeat_run_identical": same}

    out = {"seeds": sorted(rules), "methods": {}}
    for name, by_seed in methods.items():
        n = len(by_seed)
        out["methods"][name] = {
            "mean": {m: sum(r[m] for r in by_seed.values()) / n for m in METRICS},
            "vs_rules": None if name == "B rules" else compare(by_seed, rules),
            "vs_judge": None if judge is None or by_seed is judge else compare(by_seed, judge),
            "latency": latency.get(name),
            "agreement": agree.get(name),
        }
    if a.focus:
        f = methods[a.focus]
        out["focus"] = {"method": a.focus, "vs": {n: compare(f, m) for n, m in methods.items() if n != a.focus}}
    Path(a.out).write_text(json.dumps(out, indent=1), encoding="utf-8")

    print(f"seeds {out['seeds'][0]}-{out['seeds'][-1]} ({len(out['seeds'])}); difference vs rules [95% CI], wins/ties/losses")
    for name, m in out["methods"].items():
        print(f"\n{name}: " + ", ".join(f"{k} {v:.2f}" for k, v in m["mean"].items()))
        for ref in ("vs_rules", "vs_judge"):
            for k, v in (m[ref] or {}).items():
                d, lo, hi = v["diff_ci"]
                print(f"   {ref} {k:20} {d:+8.2f} [{lo:+.2f}, {hi:+.2f}]{' *' if lo > 0 or hi < 0 else '  '} {v['win_tie_loss']}")
        for k in ("latency", "agreement"):
            if m[k]:
                print("  ", k, {x: round(y, 3) if isinstance(y, float) else y for x, y in m[k].items()})

    for name, cmp in out.get("focus", {}).get("vs", {}).items():
        for k, v in cmp.items():
            d, lo, hi = v["diff_ci"]
            print(f"{a.focus} vs {name}: {k} {d:+.2f} [{lo:+.2f}, {hi:+.2f}] {v['win_tie_loss']}")


if __name__ == "__main__":
    main()
