"""P6 Step 5 — the L3 equity anchor: naive vs calibrated +fill vs true-FIFO (FIG-11).

The one figure that discharges contribution #4. Where an *independent* ground truth exists (L3 true
queue position, AAPL 2012-06-21), we compare three fill rules on the SAME book, clock and at-touch
quote — isolating the fill rule alone — and ask whether adding the calibrated fill model moves the
backtest PnL CLOSER to the true-FIFO ground truth than the naive trade-through proxy:

  naive  — a real print at/through our quote fills us (the L2 proxy; front-of-queue every time);
  +fill  — calibrated P(fill | queue_frac), FIFO-labeled on the morning (p6_fill_calibrate_aapl.py),
           evaluated on the afternoon (train/eval disjoint); stochastic → averaged over seeds;
  real   — true order-ID FIFO queue position (the independent PnL_real; headline = in-window fills).

g(cfg) = |PnL_cfg − PnL_real(in-window)|. Honesty rail (resume plan): we report whichever regime
occurs. If g(+fill) >= g(naive) we say so plainly — the crypto sensitivity study and the L2 no-go
stand regardless. CIs are a BLOCK bootstrap over 15-min afternoon blocks (fills are serially
correlated — an iid bootstrap would understate the band), nested with the +fill seed draw. Block PnL
resets inventory per block (a mild approximation; a market maker mean-reverts inventory, so block
boundaries are near-flat) — stated in §6/§7.

  make: build true_fill, calibrate the table, then
  .venv/bin/python experiments/figures/p6_l3_anchor.py
"""
import argparse
import io
import json
import subprocess
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
import polars as pl

BIN = Path("core/target/release/true_fill")
NPZ = "data/aapl_2012-06-21.npz"
FILL_TABLE = "data/aapl_fill_table.txt"
SPLIT_MS = 45_900_000          # 12:45:00 — morning calibrate | afternoon evaluate
END_MS = 57_600_000            # 16:00:00
WINDOW = f"{SPLIT_MS}-{END_MS}"
PRICE_SCALE = 1e4
MAKER_REBATE = 20.0            # price units/share credited (−maker_fee_per_share), as in Config::equity
BLOCK_MS = 15 * 60_000        # 15-minute blocks → 13 afternoon blocks
N_SEEDS = 32
N_BOOT = 5000
RNG = np.random.default_rng(20260621)

OUT_PNG = Path("experiments/p6_l3_anchor.png")
OUT_DATA = Path("experiments/data/p6/l3_anchor.parquet")
OUT_SUMMARY = Path("experiments/data/p6/l3_anchor_summary.json")

# naive = grey baseline, real = dark/solid, +fill = accent (grayscale-safe: distinct lightness).
C_NAIVE, C_FILL, C_REAL = "#9e9e9e", "#4e79a7", "#1a1a1a"


def run(extra: list[str]) -> tuple[pl.DataFrame, dict]:
    proc = subprocess.run([str(BIN), NPZ, "--quote-window", WINDOW, *extra],
                          capture_output=True, text=True, check=True)
    df = pl.read_csv(io.StringIO(proc.stdout)) if proc.stdout.strip() else pl.DataFrame()
    summ = {}
    for line in proc.stderr.splitlines():
        if line.startswith("SUMMARY "):
            summ = json.loads(line[len("SUMMARY "):])
    return df, summ


def block_ids(ts_ns: np.ndarray) -> np.ndarray:
    ms = ts_ns / 1e6
    return ((ms - SPLIT_MS) // BLOCK_MS).astype(int)


def per_block_pnl(fills: pl.DataFrame) -> np.ndarray:
    """Per-15-min-block equity INCREMENTS ($). equity(t) = cash(t) + position(t)·mid(t); the block
    increment is Δ_b = equity(boundary_b) − equity(boundary_{b-1}). These telescope — Σ_b Δ_b =
    equity at the final boundary ≈ the engine's mark-once PnL — so the point estimate and the block
    bootstrap are the SAME statistic (unlike an inventory-reset-per-block sum). They are also the
    serially-correlated units the block bootstrap resamples. Length = n_blocks."""
    n_blocks = int(np.ceil((END_MS - SPLIT_MS) / BLOCK_MS))
    out = np.zeros(n_blocks)
    if fills.height == 0:
        return out
    f = fills.sort("fill_ts")
    ts = f["fill_ts"].to_numpy()
    side = f["side"].to_numpy()
    px = f["price"].to_numpy().astype(float)
    sh = f["shares"].to_numpy().astype(float)
    mid = f["mid_at_fill"].to_numpy().astype(float)
    sign = np.where(side == "bid", 1.0, -1.0)
    dcash = (np.where(side == "bid", -px * sh, px * sh) + MAKER_REBATE * sh) / PRICE_SCALE
    cash_cum = np.cumsum(dcash)
    pos_cum = np.cumsum(sign * sh)
    b = block_ids(ts)
    prev_eq = 0.0
    for blk in range(n_blocks):
        sel = b <= blk
        if not sel.any():
            out[blk] = 0.0
            continue
        i = np.nonzero(sel)[0][-1]                       # last fill at/before this boundary
        eq = cash_cum[i] + pos_cum[i] * mid[i] / PRICE_SCALE
        out[blk] = eq - prev_eq
        prev_eq = eq
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, default=N_SEEDS)
    ap.add_argument("--nboot", type=int, default=N_BOOT)
    args = ap.parse_args()

    if not BIN.exists():
        raise SystemExit(f"{BIN} not found — (cd core && cargo build --release --bin true_fill)")
    if not Path(FILL_TABLE).exists():
        raise SystemExit(f"{FILL_TABLE} not found — run scripts/p6_fill_calibrate_aapl.py + p25 first")

    # ── 1. naive + real afternoon (deterministic, no fill table) ───────────────
    base_df, base = run([])
    real = base_df.filter(pl.col("rule") == "real")
    real_iw = real.filter(pl.col("in_window") == 1)
    naive = base_df.filter(pl.col("rule") == "naive")

    pnl_naive = base["pnl_naive"]
    pnl_real_iw = base["pnl_real_inwindow"]
    pnl_real_all = base["pnl_real_all"]

    nb_naive = per_block_pnl(naive)
    nb_real = per_block_pnl(real_iw)   # headline ground truth = in-window real
    n_blocks = len(nb_naive)

    # ── 2. +fill afternoon across seeds (spaced odd seeds: avoid the |1 collision) ─
    seeds = [2 * i + 1 for i in range(args.seeds)]
    fill_pnls, fill_nfills, fill_blocks = [], [], []
    for s in seeds:
        fdf, fsumm = run(["--fill-table", FILL_TABLE, "--seed", str(s)])
        fill_pnls.append(fsumm["pnl_fill"])
        fill_nfills.append(fsumm["n_fills_fill"])
        fill_blocks.append(per_block_pnl(fdf.filter(pl.col("rule") == "fill")))
    fill_pnls = np.array(fill_pnls)
    fill_blocks = np.array(fill_blocks)          # (n_seeds, n_blocks)
    pnl_fill_mean = float(fill_pnls.mean())

    g_naive = abs(pnl_naive - pnl_real_iw)
    g_fill = abs(pnl_fill_mean - pnl_real_iw)

    # ── 3. block bootstrap (nested with the +fill seed draw) ───────────────────
    gN, gF = np.empty(args.nboot), np.empty(args.nboot)
    for k in range(args.nboot):
        idx = RNG.integers(0, n_blocks, n_blocks)       # blocks with replacement
        pr = nb_real[idx].sum()
        gN[k] = abs(nb_naive[idx].sum() - pr)
        si = RNG.integers(0, len(seeds))                 # a random seed's +fill path
        gF[k] = abs(fill_blocks[si][idx].sum() - pr)
    ciN = (float(np.percentile(gN, 2.5)), float(np.percentile(gN, 97.5)))
    ciF = (float(np.percentile(gF, 2.5)), float(np.percentile(gF, 97.5)))
    # One-sided bootstrap p: does +fill close the gap (g_fill < g_naive)?
    p_closes = float(np.mean(gF < gN))

    # ── 4. markout panel: adverse selection, naive vs real (signed mid move) ────
    def mk(df, col):
        v = df[col].drop_nulls().to_numpy()
        return (float(v.mean()) / PRICE_SCALE, float(v.std(ddof=1) / np.sqrt(len(v))) / PRICE_SCALE) if len(v) else (np.nan, np.nan)
    mk_naive_1, mk_naive_1e = mk(naive, "markout_1s")
    mk_real_1, mk_real_1e = mk(real_iw, "markout_1s")
    mk_naive_10, mk_naive_10e = mk(naive, "markout_10s")
    mk_real_10, mk_real_10e = mk(real_iw, "markout_10s")

    summary = {
        "day": "AAPL_2012-06-21", "slice": "afternoon", "window_ms": [SPLIT_MS, END_MS],
        "block_min": BLOCK_MS // 60000, "n_blocks": n_blocks, "n_seeds": len(seeds), "n_boot": args.nboot,
        "pnl_naive": pnl_naive, "pnl_fill_mean": pnl_fill_mean, "pnl_fill_seed_std": float(fill_pnls.std(ddof=1)),
        "pnl_real_inwindow": pnl_real_iw, "pnl_real_all": pnl_real_all,
        "g_naive": g_naive, "g_naive_ci95": ciN, "g_fill": g_fill, "g_fill_ci95": ciF,
        "p_fill_closes_gap": p_closes, "gap_closed": bool(g_fill < g_naive),
        "n_fills_naive": base["n_fills_naive"], "n_fills_real": base["n_fills_real"],
        "n_fills_real_inwindow": int(real_iw.height), "n_fills_fill_mean": float(np.mean(fill_nfills)),
        "in_window_frac": base["in_window_frac"],
        "markout_naive_1s": mk_naive_1, "markout_real_1s": mk_real_1,
        "markout_naive_10s": mk_naive_10, "markout_real_10s": mk_real_10,
        "fifo_violations": base["fifo_violations"],
    }
    OUT_DATA.parent.mkdir(parents=True, exist_ok=True)
    OUT_SUMMARY.write_text(json.dumps(summary, indent=2))

    # Tidy data parquet for the figure (and for the paper's reproducibility).
    pl.DataFrame({
        "arm": ["naive", "+fill", "real_inwindow", "real_all"],
        "pnl": [pnl_naive, pnl_fill_mean, pnl_real_iw, pnl_real_all],
        "gap_to_real_iw": [g_naive, g_fill, 0.0, abs(pnl_real_all - pnl_real_iw)],
    }).write_parquet(OUT_DATA)

    # ── 5. figure: (a) PnL bars + gap CIs, (b) markout, (c) fill-count inset ────
    fig = plt.figure(figsize=(12, 5.2))
    gs = fig.add_gridspec(1, 3, width_ratios=[1.5, 1.1, 0.9], wspace=0.35)
    fig.suptitle("FIG-11 — The L3 equity anchor (NASDAQ AAPL, 2012-06-21, afternoon out-of-sample)",
                 fontsize=12, y=1.04)

    # (a) PnL bars
    axA = fig.add_subplot(gs[0, 0])
    arms = ["naive", "+fill\n(calibrated)", "real\n(in-window)", "real\n(all)"]
    vals = [pnl_naive, pnl_fill_mean, pnl_real_iw, pnl_real_all]
    cols = [C_NAIVE, C_FILL, C_REAL, "#6b6b6b"]
    bars = axA.bar(arms, vals, color=cols, edgecolor="black", linewidth=0.6)
    axA.errorbar([1], [pnl_fill_mean], yerr=[fill_pnls.std(ddof=1)], fmt="none",
                 ecolor="black", capsize=4, lw=1)
    axA.axhline(0, color="black", lw=0.8)
    axA.axhline(pnl_real_iw, color=C_REAL, ls=":", lw=1, alpha=0.6)
    axA.set_ylabel("afternoon PnL ($)")
    axA.set_title(f"g(naive)=\\${g_naive:,.0f}   g(+fill)=\\${g_fill:,.0f}\n"
                  f"{'gap CLOSES' if g_fill < g_naive else 'gap does NOT close'} "
                  f"(block-bootstrap P={p_closes:.2f})", fontsize=9.5)
    for b2, v in zip(bars, vals):
        axA.text(b2.get_x() + b2.get_width() / 2, v + (120 if v >= 0 else -220),
                 f"\\${v:,.0f}", ha="center", fontsize=8)
    axA.grid(axis="y", alpha=0.25)

    # (b) markout
    axB = fig.add_subplot(gs[0, 1])
    x = np.arange(2)
    w = 0.38
    axB.bar(x - w/2, [mk_naive_1, mk_naive_10], w, yerr=[mk_naive_1e, mk_naive_10e],
            color=C_NAIVE, edgecolor="black", lw=0.6, capsize=3, label="naive")
    axB.bar(x + w/2, [mk_real_1, mk_real_10], w, yerr=[mk_real_1e, mk_real_10e],
            color=C_REAL, edgecolor="black", lw=0.6, capsize=3, label="real (in-window)")
    axB.axhline(0, color="black", lw=0.8)
    axB.set_xticks(x); axB.set_xticklabels(["+1 s", "+10 s"])
    axB.set_ylabel("mean signed markout ($/sh × scale)")
    axB.set_title("Adverse selection\n(negative = run over after fill)", fontsize=9.5)
    axB.legend(fontsize=8); axB.grid(axis="y", alpha=0.25)

    # (c) fill-count inset
    axC = fig.add_subplot(gs[0, 2])
    nf = [base["n_fills_naive"], float(np.mean(fill_nfills)), base["n_fills_real"]]
    axC.bar(["naive", "+fill", "real"], nf, color=[C_NAIVE, C_FILL, C_REAL],
            edgecolor="black", lw=0.6)
    for i, v in enumerate(nf):
        axC.text(i, v, f"{v:,.0f}", ha="center", va="bottom", fontsize=8)
    axC.set_ylabel("afternoon fills")
    axC.set_title(f"Fill counts\n(naive overfills {base['n_fills_naive']/max(base['n_fills_real'],1):.0f}×;\n"
                  f"in-window {base['in_window_frac']*100:.0f}%)", fontsize=9.5)
    axC.grid(axis="y", alpha=0.25)

    fig.text(0.5, 0.005,
             "Headline = in-window real fills (contaminated fills under-count the real queue → optimistic). "
             "In-window subset is selection-biased toward small-queue states (low power, not degeneracy). "
             "PnL_real is zero-latency; CIs = 15-min block bootstrap × +fill seeds.",
             ha="center", fontsize=7, style="italic", color="#444")
    fig.subplots_adjust(top=0.80)
    fig.savefig(OUT_PNG, dpi=130, bbox_inches="tight")

    print(f"wrote {OUT_PNG}")
    print(f"wrote {OUT_DATA}  and  {OUT_SUMMARY}")
    print("\n── L3 anchor (afternoon, out-of-sample) ──")
    print(f"  PnL_naive           = ${pnl_naive:,.0f}")
    print(f"  PnL_+fill  (mean)   = ${pnl_fill_mean:,.0f}  (seed sd ${fill_pnls.std(ddof=1):,.0f}, n_seeds={len(seeds)})")
    print(f"  PnL_real (in-window)= ${pnl_real_iw:,.0f}   [ground truth]")
    print(f"  PnL_real (all)      = ${pnl_real_all:,.0f}")
    print(f"  g(naive) = ${g_naive:,.0f}  95% CI [{ciN[0]:,.0f}, {ciN[1]:,.0f}]")
    print(f"  g(+fill) = ${g_fill:,.0f}  95% CI [{ciF[0]:,.0f}, {ciF[1]:,.0f}]")
    print(f"  => {'gap CLOSES' if g_fill < g_naive else 'gap does NOT close'}; "
          f"P(g_fill < g_naive) under block bootstrap = {p_closes:.3f}")
    print(f"  fills: naive {base['n_fills_naive']}  +fill {np.mean(fill_nfills):.0f}  real {base['n_fills_real']}")


if __name__ == "__main__":
    main()
