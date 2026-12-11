"""P6.2 pt 2 — the L3 true-FIFO fill data generator (feeds the Step-5 equity-anchor figure).

Drives the Rust `true_fill` binary on a converted LOBSTER `.npz`, capturing the per-fill stream
(stdout CSV; both the true-FIFO `real` arm and the trade-through `naive` arm, one `rule` column)
and the run summary (one `SUMMARY {...}` JSON line on stderr). Writes:

  experiments/data/p6/true_fill.parquet   — tidy per-fill records (real + naive, time-stamped,
                                             markout +1s/+10s, in_window flag, shares_ahead)
  experiments/data/p6/true_fill_summary.json

This is logged NOW (figure-track rule): Step 5's `experiments/figures/p6_l3_anchor.py` renders the
anchor figure + block-bootstrap g(naive) straight from this parquet, never re-running the binary.

The headline is PnL_real over the IN-WINDOW fills (fully-observed queue). The in-window-clean subset
is selection-biased toward SMALL-queue situations where the true-FIFO rule ≈ the naive proxy (the
fills with the largest real queue ahead are the ones most likely to touch an anonymous seed /
silent-entry share and be flagged out-of-window), so a small clean g(naive) is LOW POWER, not
evidence of degeneracy. PnL_real is a zero-latency estimate; contaminated fills are optimistic
(ahead under-counted → we fill too early), which is exactly why the in-window number is the headline.

  python experiments/figures/p6_true_fill.py --npz data/aapl_2012-06-21.npz
"""
import argparse
import io
import json
import subprocess
from pathlib import Path

import polars as pl

BIN = Path("core/target/release/true_fill")


def run(npz: str, grid_ms: int) -> tuple[pl.DataFrame, dict]:
    if not BIN.exists():
        raise SystemExit(f"{BIN} not found — build it: (cd core && cargo build --release --bin true_fill)")
    cmd = [str(BIN), npz, "--grid-ms", str(grid_ms)]
    proc = subprocess.run(cmd, capture_output=True, text=True, check=True)
    df = pl.read_csv(io.StringIO(proc.stdout))
    # The summary is the one stderr line starting with "SUMMARY ".
    summary = {}
    for line in proc.stderr.splitlines():
        if line.startswith("SUMMARY "):
            summary = json.loads(line[len("SUMMARY "):])
    return df, summary


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--npz", default="data/aapl_2012-06-21.npz", help="converted LOBSTER day")
    ap.add_argument("--grid-ms", type=int, default=1000, help="decision grid (ms)")
    ap.add_argument("--out", default="experiments/data/p6/true_fill.parquet")
    args = ap.parse_args()

    df, summary = run(args.npz, args.grid_ms)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    df.write_parquet(out)
    summ_path = out.with_name("true_fill_summary.json")
    summ_path.write_text(json.dumps(summary, indent=2))

    # Quick sanity table (both arms), straight from the per-fill frame.
    real = df.filter(pl.col("rule") == "real")
    naive = df.filter(pl.col("rule") == "naive")
    iw = real.filter(pl.col("in_window") == 1)
    print(f"wrote {out}  ({df.height} per-fill rows)  and {summ_path}")
    print("--- summary ---")
    for k in ("pnl_naive", "pnl_real_all", "pnl_real_inwindow", "g_naive_all",
              "g_naive_inwindow", "n_fills_real", "n_fills_naive", "in_window_frac",
              "mean_markout_1s", "mean_markout_10s", "fifo_violations"):
        print(f"  {k:>18}: {summary.get(k)}")
    print(f"  real fills: {real.height}  (in-window {iw.height}, "
          f"contaminated {real.height - iw.height})   naive fills: {naive.height}")
    print("\nInterpretation: g(naive) = |PnL_naive − PnL_real| is now a MEASURED number, not an "
          "identity. The in-window value is the headline (see module docstring on the bias).")


if __name__ == "__main__":
    main()
