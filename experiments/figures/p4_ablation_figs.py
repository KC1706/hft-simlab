"""FIG-9 (PnL waterfall) + TAB-1 (marginal-effect table) + the decision-grid sensitivity panel +
the interpretable-unit headline — all regenerated deterministically from the ablation parquets.

Reproducibility: reads ONLY experiments/ablation/results*.parquet (produced by run_ablation.py);
no experiments are re-run here. One command regenerates every camera-ready number and figure.

Statistics (addressing the 3-reviewer audit):
  * CIs are a BCa bootstrap over SIMULATOR SEEDS on ONE day — a seed-level Monte-Carlo CI, NOT a
    day-to-day generalization CI. We have two days (A calibration, B held-out) and report them as
    two point estimates side by side, never pooled (paper/DRAFT.md §4).
  * At the naive->+fill step the naive arm is deterministic (no RNG in naive fills), so that CI is a
    one-sample CI on +fill, not a paired difference — flagged in the table.
  * Multiple comparisons: a two-sided bootstrap p-value per component test, Benjamini-Hochberg
    corrected across all tests; "sig" = BH-adjusted p < 0.05 (deterministic effects are exact).
  * Headline reported in interpretable units: absolute USDT, USDT/fill, and bps of traded notional
    (notional recovered exactly from the maker fee: fee = MAKER_FEE * notional).

Headline decision grid = 1000 ms (matches the 1 s fill-calibration horizon and the committed Day A/B
analysis). The grid-sensitivity panel shows how the fill correction scales as the grid shrinks.

Usage:  .venv/bin/python experiments/figures/p4_ablation_figs.py
"""
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
import polars as pl
from pathlib import Path
from scipy import stats

HEADLINE_GRID = 1000
MAKER_FEE = 0.0002  # core/src/bin/backtest.rs: maker fee = 0.0002 * notional (used to recover notional)
CONFIG_ORDER = ["naive", "+fill", "+fill+latency", "+fill+latency+impact"]
COMP_OF = {"+fill": "fill", "+fill+latency": "latency", "+fill+latency+impact": "impact"}
DAY_FILES = [("A (2026-05-01, calibration)", "experiments/ablation/results.parquet"),
             ("B (2026-06-01, held-out)", "experiments/ablation/results_dayB.parquet")]
GRIDSWEEP = "experiments/ablation/results_gridsweep.parquet"
SUBJECTS = [("mm", 20.0), ("mm", 40.0), ("mm", 60.0), ("mm", 80.0), ("ofi", 60.0), ("rl", 60.0)]
OUT_FIG = Path("experiments/p4_waterfall.png")
OUT_GRID = Path("experiments/p4_gridsweep.png")
OUT_TAB_MD = Path("paper/tab1_ablation.md")
OUT_TAB_CSV = Path("paper/tab1_ablation.csv")

# colour-blind-safe (Okabe-Ito); Day A vs Day B distinct, naive baseline grey (FIGURES.md scheme).
C_DAYA, C_DAYB, C_NAIVE = "#0072B2", "#D55E00", "#999999"


def label_of(strat, hs):
    return {"ofi": "ofi-taker", "rl": "rl-mm"}.get(strat, f"mm(1/2={hs:.0f})")


def bca_ci(d, B=10000, alpha=0.05, rng_seed=0):
    """BCa bootstrap CI + two-sided bootstrap p-value for H0: mean(d)=0. Deterministic d -> point."""
    d = np.asarray(d, float)
    d = d[np.isfinite(d)]
    n = len(d)
    if n == 0:
        return np.nan, np.nan, np.nan, np.nan, True
    theta = float(d.mean())
    if d.std() == 0.0:  # deterministic component (e.g. taker fill/latency) — exact, not bootstrapped
        p = 0.0 if theta != 0.0 else 1.0
        return theta, theta, theta, p, True
    rng = np.random.default_rng(rng_seed)
    boot = d[rng.integers(0, n, size=(B, n))].mean(axis=1)
    z0 = stats.norm.ppf((np.sum(boot < theta) + 0.5) / (B + 1))
    jk = np.array([np.delete(d, i).mean() for i in range(n)])
    jbar = jk.mean()
    den = 6.0 * (np.sum((jbar - jk) ** 2) ** 1.5)
    a = (np.sum((jbar - jk) ** 3) / den) if den != 0 else 0.0
    def adj(z):
        return float(stats.norm.cdf(z0 + (z0 + z) / (1 - a * (z0 + z))))
    lo = float(np.percentile(boot, 100 * adj(stats.norm.ppf(alpha / 2))))
    hi = float(np.percentile(boot, 100 * adj(stats.norm.ppf(1 - alpha / 2))))
    p = 2.0 * min((boot < 0).mean(), (boot > 0).mean())
    return theta, lo, hi, float(p), False


def bh(pvals):
    """Benjamini-Hochberg adjusted p-values."""
    p = np.asarray(pvals, float)
    m = len(p)
    order = np.argsort(p)
    adj = np.empty(m)
    prev = 1.0
    for rank, idx in enumerate(reversed(order), start=1):
        k = m - rank + 1
        prev = min(prev, p[idx] * m / k)
        adj[idx] = prev
    return adj


def load_headline(path):
    df = pl.read_parquet(path)
    if "grid_ms" in df.columns:
        df = df.filter(pl.col("grid_ms") == HEADLINE_GRID)
    return df


def marginal_rows(day_name, df):
    """Per subject x component: BCa mean + CI + bootstrap p (pre-BH)."""
    rows = []
    for strat, hs in SUBJECTS:
        sel = (pl.col("strategy") == strat) & (pl.col("half_spread") == hs)
        if df.filter(sel).is_empty():
            continue
        for a, b in zip(CONFIG_ORDER, CONFIG_ORDER[1:]):
            pa = df.filter(sel & (pl.col("config") == a)).sort("seed")["pnl"].to_numpy()
            pb = df.filter(sel & (pl.col("config") == b)).sort("seed")["pnl"].to_numpy()
            m, lo, hi, p, det = bca_ci(pb - pa)
            rows.append(dict(day=day_name, subject=label_of(strat, hs), component=COMP_OF[b],
                             d=m, lo=lo, hi=hi, p=p, det=det))
    return rows


def interpretable_headline(df, day_name):
    """fill ΔPnL for makers in USDT, USDT/fill, and bps of traded notional (notional=fees/MAKER_FEE)."""
    print(f"\n[headline @ grid={HEADLINE_GRID}ms] fill correction on day {day_name} (makers):")
    for strat, hs in SUBJECTS:
        if strat != "mm":
            continue
        sel = (pl.col("strategy") == strat) & (pl.col("half_spread") == hs)
        na = df.filter(sel & (pl.col("config") == "naive")).sort("seed")
        fi = df.filter(sel & (pl.col("config") == "+fill")).sort("seed")
        if na.is_empty() or fi.is_empty():
            continue
        dpnl = (fi["pnl"].to_numpy() - na["pnl"].to_numpy()).mean()
        fills = fi["fills"].to_numpy().mean()
        notional = fi["fees"].to_numpy().mean() / MAKER_FEE  # USDT traded notional on the +fill arm
        per_fill = dpnl / fills if fills else float("nan")
        bps = dpnl / notional * 1e4 if notional else float("nan")
        print(f"   {label_of(strat,hs):>12}: ΔPnL {dpnl:+7.2f} USDT | {per_fill*1e3:+6.2f} mUSDT/fill "
              f"| {bps:+6.2f} bps of notional  (naive PnL {na['pnl'].mean():+.1f})")


def fig9(day_data):
    """Waterfall: PnL vs config, one panel per subject, Day A & Day B overlaid, seed-dispersion band."""
    fig, axes = plt.subplots(2, 3, figsize=(15, 8.5))
    x = np.arange(len(CONFIG_ORDER))
    for ax, (strat, hs) in zip(axes.flat, SUBJECTS):
        for (day_name, df), color in zip(day_data, (C_DAYA, C_DAYB)):
            sel = (pl.col("strategy") == strat) & (pl.col("half_spread") == hs)
            means, los, his = [], [], []
            for cfg in CONFIG_ORDER:
                v = df.filter(sel & (pl.col("config") == cfg))["pnl"].to_numpy()
                means.append(np.mean(v) if len(v) else np.nan)
                los.append(np.percentile(v, 5) if len(v) else np.nan)
                his.append(np.percentile(v, 95) if len(v) else np.nan)
            ax.plot(x, means, "-o", color=color, ms=4, label=f"day {day_name.split(' ')[0]}")
            ax.fill_between(x, los, his, color=color, alpha=0.15)
        ax.axhline(0, color=C_NAIVE, lw=0.8, ls=":")
        ax.set_title(label_of(strat, hs))
        ax.set_xticks(x)
        ax.set_xticklabels(["naive", "+fill", "+lat", "+impact"], rotation=20, fontsize=8)
        ax.set_ylabel("PnL (USDT)")
        ax.grid(alpha=0.25)
        ax.legend(fontsize=8, loc="best")
    fig.suptitle(f"FIG-9  Backtested PnL across the realism ablation (grid={HEADLINE_GRID} ms; "
                 f"band = 5-95th pct over seeds)", fontsize=12)
    fig.tight_layout()
    fig.savefig(OUT_FIG, dpi=120, bbox_inches="tight")
    print(f"[fig] wrote {OUT_FIG}")


def grid_panel():
    if not Path(GRIDSWEEP).exists():
        print(f"[grid] {GRIDSWEEP} not found — skipping grid-sensitivity panel")
        return
    df = pl.read_parquet(GRIDSWEEP)
    grids = sorted(df["grid_ms"].unique().to_list())
    fig, ax = plt.subplots(figsize=(7, 5))
    for strat, hs in SUBJECTS:
        sel = (pl.col("strategy") == strat) & (pl.col("half_spread") == hs)
        if df.filter(sel).is_empty():
            continue
        ys = []
        for g in grids:
            dg = df.filter(sel & (pl.col("grid_ms") == g))
            pa = dg.filter(pl.col("config") == "naive").sort("seed")["pnl"].to_numpy()
            pb = dg.filter(pl.col("config") == "+fill").sort("seed")["pnl"].to_numpy()
            ys.append((pb - pa).mean() if len(pa) and len(pa) == len(pb) else np.nan)
        ax.plot(grids, ys, "-o", ms=4, label=label_of(strat, hs))
    ax.axhline(0, color=C_NAIVE, lw=0.8, ls=":")
    ax.axvline(HEADLINE_GRID, color="k", lw=0.8, ls="--", alpha=0.5)
    ax.set_xscale("log")
    ax.set_xlabel("decision grid (ms, log)")
    ax.set_ylabel("fill correction ΔPnL (USDT)")
    ax.set_title("Decision-grid sensitivity of the fill correction (Day A)")
    ax.grid(alpha=0.25)
    ax.legend(fontsize=8)
    fig.tight_layout()
    fig.savefig(OUT_GRID, dpi=120, bbox_inches="tight")
    print(f"[fig] wrote {OUT_GRID}")


def main():
    day_data = [(name, load_headline(path)) for name, path in DAY_FILES if Path(path).exists()]
    if not day_data:
        raise SystemExit("no results parquet found — run run_ablation.py first")

    # TAB-1: marginal effects, BCa CI + BH-corrected significance across all tests.
    all_rows = []
    for name, df in day_data:
        all_rows += marginal_rows(name, df)
    padj = bh([r["p"] for r in all_rows])
    for r, pa in zip(all_rows, padj):
        r["p_bh"] = pa
        r["sig"] = "yes" if pa < 0.05 else "no"

    OUT_TAB_CSV.parent.mkdir(parents=True, exist_ok=True)
    pl.DataFrame(all_rows).write_csv(OUT_TAB_CSV)
    lines = ["| day | subject | component | ΔPnL (USDT) | 95% BCa CI | BH p | sig |",
             "|---|---|---|---:|---|---:|:-:|"]
    for r in all_rows:
        ci = "(deterministic)" if r["det"] else f"[{r['lo']:+.2f}, {r['hi']:+.2f}]"
        lines.append(f"| {r['day']} | {r['subject']} | {r['component']} | {r['d']:+.2f} | {ci} | "
                     f"{r['p_bh']:.3f} | {r['sig']} |")
    note = ("\n*CIs are a BCa bootstrap over simulator seeds on ONE day (seed-level Monte-Carlo, not "
            "a generalization CI); p-values Benjamini-Hochberg corrected across all component tests. "
            "At naive->+fill the naive arm is deterministic, so that CI is a one-sample CI on +fill. "
            "Deterministic effects (the taker) are exact.*\n")
    OUT_TAB_MD.write_text("\n".join(lines) + "\n" + note)
    print(f"[tab] wrote {OUT_TAB_MD} and {OUT_TAB_CSV}")
    print("\n".join(lines))

    fig9(day_data)
    grid_panel()
    for name, df in day_data:
        interpretable_headline(df, name.split(" ")[0])


if __name__ == "__main__":
    main()
