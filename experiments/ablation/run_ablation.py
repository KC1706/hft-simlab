"""P4 — the sim-to-real ablation sweep (data generator).

Sweeps (strategy x realism-config x seed x decision-grid) by driving the Rust `backtest --csv`
binary in PARALLEL (one process per core; the binary streams the .npz so peak RSS is ~5 MB, so the
sweep is CPU-bound, not memory-bound), and writes a tidy parquet. All confidence intervals, the
FIG-9 waterfall and the TAB-1 table are produced from that parquet by
`experiments/figures/p4_ablation_figs.py` — this script only generates data and prints a quick
seed-level sanity table.

IMPORTANT (what a "seed" is): a seed only reseeds the simulator's internal PRNGs (the exponential
fill hazard and the latency draw). So dispersion across seeds is *simulator Monte-Carlo* noise on a
single day — NOT day-to-day generalization. We have two days (A calibration, B held-out); they are
reported as two point estimates, never pooled into a generalization CI. See docs/PHASE4_ABLATION_DESIGN.md
and paper/DRAFT.md §4 (the seed-level-significance caveat).

  # headline (both days, grid 100 ms, 100 seeds):
  python experiments/ablation/run_ablation.py --npz data/btcusdt_20260501_0000_0656.npz --seeds 100
  python experiments/ablation/run_ablation.py --npz data/btcusdt_20260601_dayB.npz   --seeds 100 \
         --out experiments/ablation/results_dayB.parquet
  # decision-grid sensitivity (Day A, lighter):
  python experiments/ablation/run_ablation.py --npz data/btcusdt_20260501_0000_0656.npz --seeds 32 \
         --grids 50,100,200 --out experiments/ablation/results_gridsweep.parquet
"""
import argparse
import io
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import polars as pl

BIN = Path("core/target/release/backtest")
CONFIG_ORDER = ["naive", "+fill", "+fill+latency", "+fill+latency+impact"]


def bootstrap_ci(diffs, B=10000, level=95, seed=0):
    """Mean of paired per-seed ΔPnL with a percentile bootstrap CI. Deterministic diffs (the OFI
    taker: all seeds identical) collapse to a point, the honest answer there. NOTE: this is a
    *seed-level* Monte-Carlo CI on one day, not a generalization CI (see module docstring). The
    camera-ready CIs (BCa) are computed in p4_ablation_figs.py; this is a quick sanity check."""
    d = np.asarray(diffs, dtype=float)
    d = d[np.isfinite(d)]
    if len(d) == 0:
        return np.nan, np.nan, np.nan
    if d.std() == 0.0:  # deterministic component effect — no seed noise to bootstrap
        return d.mean(), d.mean(), d.mean()
    rng = np.random.default_rng(seed)
    idx = rng.integers(0, len(d), size=(B, len(d)))
    means = d[idx].mean(axis=1)
    lo, hi = (100 - level) / 2, 100 - (100 - level) / 2
    return d.mean(), float(np.percentile(means, lo)), float(np.percentile(means, hi))


def one_run(npz, strategy, half_spread, seed, grid_ms, rl_weights):
    cmd = [str(BIN), npz, "--csv", "--strategy", strategy,
           "--half-spread", str(half_spread), "--seed", str(seed), "--grid-ms", str(grid_ms)]
    if strategy == "rl":
        cmd += ["--rl-weights", rl_weights]
    out = subprocess.run(cmd, capture_output=True, text=True, check=True).stdout
    df = pl.read_csv(io.StringIO(out))
    return df.with_columns(pl.lit(grid_ms).alias("grid_ms"))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--npz", required=True, help="the day to backtest")
    ap.add_argument("--half-spreads", default="20,40,60,80", help="MM strategy variants (ticks)")
    ap.add_argument("--seeds", type=int, default=100, help="seeds per cell (simulator Monte-Carlo)")
    ap.add_argument("--grids", default="100", help="decision-grid(s) in ms, comma-separated")
    ap.add_argument("--out", default="experiments/ablation/results.parquet")
    ap.add_argument("--workers", type=int, default=max(1, (os.cpu_count() or 4) - 1),
                    help="parallel backtest processes (binary is ~5 MB RSS, so CPU-bound)")
    ap.add_argument("--rl-weights", default="experiments/rl/rl_mm.weights.txt",
                    help="trained RL-MM policy; the rl subject is added only if this file exists")
    args = ap.parse_args()

    if not BIN.exists():
        raise SystemExit(f"{BIN} not found — build it: (cd core && cargo build --release --bin backtest)")

    grids = [int(x) for x in args.grids.split(",")]
    mm_hs = [float(x) for x in args.half_spreads.split(",")]
    # subjects: a MAKER FAMILY sampled at several half-spreads + the OFI taker (half_spread nominal,
    # ignored) + the learned RL-MM (a policy-gradient quoter; Entry 18 — it collapsed to tight
    # quoting, so it is not an independent 6th subject but a learned point near mm(½=20)).
    subjects = [("mm", hs) for hs in mm_hs] + [("ofi", 60.0)]
    if Path(args.rl_weights).exists():
        subjects.append(("rl", 60.0))
    else:
        print(f"[ablation] NOTE: {args.rl_weights} not found — skipping the RL-MM subject. "
              f"Train it: .venv/bin/python experiments/rl/train_rl_mm.py --npz {args.npz}")

    tasks = [(strat, hs, seed, g)
             for strat, hs in subjects
             for seed in range(1, args.seeds + 1)
             for g in grids]
    print(f"[ablation] {len(subjects)} subjects x {args.seeds} seeds x {len(grids)} grid(s) "
          f"= {len(tasks)} runs on {args.workers} workers (~20 s/run)...")
    with ThreadPoolExecutor(max_workers=args.workers) as ex:
        frames = list(ex.map(lambda t: one_run(args.npz, t[0], t[1], t[2], t[3], args.rl_weights), tasks))
    df = pl.concat(frames)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    df.write_parquet(args.out)
    print(f"[ablation] {len(df)} rows -> {args.out}\n")

    # Quick seed-level sanity table at the primary grid (full stats live in p4_ablation_figs.py).
    g0 = 100 if 100 in grids else grids[0]
    d0 = df.filter(pl.col("grid_ms") == g0)
    print(f"marginal realism effect @ grid={g0}ms — mean ΔPnL [95% seed-level bootstrap CI], "
          f"sig = CI excludes 0 (one day, NOT a generalization CI):")
    print(f"{'subject':>13} | {'component':>8} | {'ΔPnL':>8} | {'95% CI (seed)':>20} | sig")
    print("-" * 66)
    transitions = [(a, b, b.split("+")[-1]) for a, b in zip(CONFIG_ORDER, CONFIG_ORDER[1:])]
    for strat, hs in subjects:
        label = {"ofi": "ofi-taker", "rl": "rl-mm"}.get(strat, f"mm(½={hs:.0f})")
        sel = (pl.col("strategy") == strat) & (pl.col("half_spread") == hs)
        for a, b, comp in transitions:
            pa = d0.filter(sel & (pl.col("config") == a)).sort("seed")["pnl"].to_numpy()
            pb = d0.filter(sel & (pl.col("config") == b)).sort("seed")["pnl"].to_numpy()
            m, lo, hi = bootstrap_ci(pb - pa)
            sig = "yes" if (lo > 0 and hi > 0) or (lo < 0 and hi < 0) else " no"
            ci = "(deterministic)" if lo == hi else f"[{lo:+.3f}, {hi:+.3f}]"
            print(f"{label:>13} | {comp:>8} | {m:>+8.3f} | {ci:>20} | {sig}")
        print()
    print("  NOTE: CIs are simulator-seed Monte-Carlo on ONE day. Multiple-comparisons (BH) and the "
          "camera-ready BCa CIs are applied in experiments/figures/p4_ablation_figs.py.")


if __name__ == "__main__":
    main()
