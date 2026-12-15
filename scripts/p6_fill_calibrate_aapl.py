"""P6 Step 5 — calibrate the AAPL fill model on FIFO-consistent labels (morning, in-window).

The Step-2 crypto fill model was labeled on L2 under the *any-decrease* / *trade-only* proxies
(scripts/p22_fill_label.py). For the L3 anchor we must calibrate on the SAME ground-truth rule the
`PnL_real` arm uses — true order-ID FIFO queue position — else the `+fill` arm is tested against a
target it was not trained for (a mismatch the resume plan calls out explicitly). So the labels here
come from `true_fill --emit-labels`: every grid step it places an at-touch quote, drains the real
shares ahead by the FIFO rule, and reports whether that quote filled within its one-second life, at
the queue fraction `level_qty/(level_qty+lot)` the `+fill` arm queries.

Train/eval discipline (avoids leakage):
  * calibrate on the MORNING slice only  (ts_placed <  SPLIT), evaluate the anchor on the afternoon;
  * use only IN-WINDOW labels (queue fully observed) — contaminated placements under-count the real
    queue ahead, so their fill labels are optimistic (same honesty rail as PnL_real's headline).

Isotonic P(fill | queue_frac), monotone non-increasing (queue priority only ever helps), per side —
exactly the P2.2 estimator (scripts/p22_fill_calibrate.py), here on FIFO labels. The at-touch maker
lives at queue_frac in ~[0.5, 1.0]; the curve is supported there and clipped flat outside, which is
all the `+fill` arm ever reads (Horizon::S1). The 1 s curve is copied into the 10 s/60 s slots so the
runtime table has the 12 curves p25 expects; the `+fill` arm uses S1 only.

  .venv/bin/python scripts/p6_fill_calibrate_aapl.py
then:
  .venv/bin/python scripts/p25_gen_fill_tables.py --src experiments/data/p6/aapl_fill_model.json \
      --emit-runtime data/aapl_fill_table.txt
"""
import io
import json
import subprocess
from pathlib import Path

import numpy as np
import polars as pl
from sklearn.isotonic import IsotonicRegression

BIN = Path("core/target/release/true_fill")
NPZ = "data/aapl_2012-06-21.npz"
SPLIT_MS = 45_900_000  # 12:45:00 — the true midpoint of the 09:30–16:00 LOBSTER day
SPLIT_NS = SPLIT_MS * 1_000_000
OUT_MODEL = Path("experiments/data/p6/aapl_fill_model.json")
OUT_LABELS = Path("experiments/data/p6/aapl_fill_labels.parquet")

KEYS = [
    "bid_trade_1s", "bid_trade_10s", "bid_trade_60s",
    "bid_any_1s", "bid_any_10s", "bid_any_60s",
    "ask_trade_1s", "ask_trade_10s", "ask_trade_60s",
    "ask_any_1s", "ask_any_10s", "ask_any_60s",
]


def emit_labels() -> pl.DataFrame:
    if not BIN.exists():
        raise SystemExit(f"{BIN} not found — (cd core && cargo build --release --bin true_fill)")
    proc = subprocess.run([str(BIN), NPZ, "--emit-labels"], capture_output=True, text=True, check=True)
    print(proc.stderr.strip())
    return pl.read_csv(io.StringIO(proc.stdout))


def main():
    df = emit_labels()
    OUT_LABELS.parent.mkdir(parents=True, exist_ok=True)
    df.write_parquet(OUT_LABELS)
    print(f"labels: {df.height} rows -> {OUT_LABELS}")

    # Train slice: morning, in-window only.
    train = df.filter((pl.col("ts_placed") < SPLIT_NS) & (pl.col("in_window") == 1))
    n_morn = df.filter(pl.col("ts_placed") < SPLIT_NS).height
    print(f"morning rows={n_morn}  in-window-clean train rows={train.height}")

    x_grid = np.linspace(0.0, 1.0, 101)
    model = {}
    curves = {}  # side -> y on x_grid
    for side_int, side_str in [(0, "bid"), (1, "ask")]:
        d = train.filter(pl.col("side") == side_int)
        frac = d["queue_frac"].to_numpy()
        y = d["filled"].to_numpy().astype(float)
        iso = IsotonicRegression(increasing=False, out_of_bounds="clip")
        iso.fit(frac, y)
        y_grid = iso.predict(x_grid)
        curves[side_str] = y_grid
        print(f"  {side_str}: train n={len(y)}  raw fill rate={y.mean():.4f}  "
              f"P(fill|frac=0.5)={np.interp(0.5, x_grid, y_grid):.4f}  "
              f"P(fill|frac=0.9)={np.interp(0.9, x_grid, y_grid):.4f}")

    # One FIFO curve per side, copied into all three horizons and both criteria slots (the +fill arm
    # reads Any/S1 only; the others exist so the runtime table has the 12 curves p25 validates).
    for k in KEYS:
        side = "bid" if k.startswith("bid") else "ask"
        model[k] = {"x": x_grid.tolist(), "y": curves[side].tolist()}

    OUT_MODEL.write_text(json.dumps(model, indent=2))
    print(f"wrote {OUT_MODEL}")


if __name__ == "__main__":
    main()
