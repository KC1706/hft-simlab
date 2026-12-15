# HFT-SimLab

**A market simulator whose backtest PnL provably matches reality — and a measurement of
exactly which realism components (queue/fill model, latency model, impact feedback) close
that gap, and by how much.** The measurement itself is the intended research contribution.

Naive backtests lie in four mechanical ways: they over-fill passive orders (no queue),
act on stale-free book state (no latency), replay a frozen tape (no impact), and ignore that
other participants would react (no feedback). HFT-SimLab models each lie honestly, **calibrates
it from real data**, and ablates it — quantifying the PnL-prediction error each one costs.

See [`PLAN.md`](PLAN.md) for the full roadmap and [`docs/JOURNAL.md`](docs/JOURNAL.md) for the
learning journal (theory + papers + every design decision, written as the project progresses).

## Status

| Phase | Description | State |
|-------|-------------|:-----:|
| **P0** | Data pipeline (Tardis.dev L2+trades → `.npz`) + naive market-making baseline | ✅ |
| **P1.1** | Minimal L2 order book in Rust, from scratch (`lob-core`) | ✅ |
| **P1.2** | Streaming `.npz` replay + level-for-level parity vs hftbacktest + benchmark | ✅ |
| **P1.3** | Microstructure measurement: stylized facts (OFI, fat tails, long-memory flow) | ✅ |
| **P2.1** | Reconnaissance: document hftbacktest's queue + latency models and their failure modes | ✅ |
| **P2.2** | Calibrated fill-probability model (virtual-order labeling + isotonic regression) | ✅ |
| **P2.3** | Calibrated latency model with race dynamics (log-normal + race-aware jitter) | ✅ |
| **P2.4** | Market-impact feedback kernel (Bouchaud propagator, square-root law) | ✅ |
| **P2.5** | Phase-2 integration: unified ablation backtest `{naive\|+fill\|+latency\|+impact}` | ✅ |
| **P2.6** | Event-level fills (continuous-time scheduling) — latency layer now measurable | ✅ |
| **P3.1** | Generative market: L2→TRADES/LOBSTER adapter + model scoping | ✅ |
| **P3.2** | Train TRADES on Kaggle (scaffold + driver; ~10M-param model trains) | ◐ |
| **P3.3** | Stylized-fact validation suite (KS distances, real-vs-real floor verified) | ✅ |
| **P3.4** | Generate from checkpoint, score realism, autoregressive book coupling | ✅ |
| **P4** | MM/taker/RL ablation, held-out Day B, bootstrap CIs — **reframed** (see below) | ✅ |
| **P6.1** | LOBSTER ITCH convert + book-parity; level-10 incompleteness finding | ✅ |
| **P6.2** | Equity-correct backtest + LOBSTER trades (pt 1); true order-ID FIFO fills → independent `PnL_real` (pt 2, 39 tests + byte-exact cross-check); **L3 anchor (pt 3): naive vs calibrated-`+fill` vs true-FIFO — g(naive) $7.9k CLOSES to g(+fill) $2.3k on AAPL afternoon, block-bootstrap P=0.98 (FIG-11)** | ✅ |
| **P5** | Write-up: reproducible preprint built (`make paper` → 12pp, 7 figures; §6 L3-anchor + §7 reproducibility); arXiv/workshop submission next | ✅ |

> **Publication pivot (2026-12-01, after a 3-reviewer audit).** The crypto-L2 metric is degenerate
> (`g(naive)=0` by construction — Journal Entry 19), so the paper is reframed from "measuring the
> reality gap" to: an **open, ablatable LOB simulator** + a strategy-dependent **PnL-sensitivity
> decomposition** + a named **L2 no-go result** + one **properly reconstructed L3 equity anchor**
> (P6.2). The TRADES generative model is demoted to an appendix. Full plan + resume state:
> `docs/JOURNAL.md` Entry 21 and `~/.claude-work/plans/path-b-add-valiant-deer-*.md`.

## Layout

```
hft-simlab/
├── core/          Rust crate `lob-core`: order book, streaming replay, latency & impact models
│   ├── src/         book.rs · events.rs · npz.rs · latency.rs · impact.rs
│   └── src/bin/     replay.rs · backtest.rs · fill_labeler.rs · true_fill.rs · lobster_parity.rs · latency_profiler.rs
├── scripts/       Python (uv): data conversion, calibration, parity, benchmarks (p0…p24)
├── experiments/   figure scripts + rendered figures (intermediate parquet is gitignored)
├── docs/          JOURNAL.md — the learning journal
├── paper/         DRAFT.md · FIGURES.md · NOTES.md — the parallel paper track
├── refs/          read-only reference clones (not committed — see refs/README.md)
└── data/          market data (not committed — regenerable, see scripts/p0_convert.py)
```

## Reproduce

```bash
# 1. Rust core (zero deps beyond flate2)
cd core && cargo test && cargo build --release

# 2. Python analysis env (uv)
uv venv && uv pip install -r requirements.txt   # polars, scikit-learn, matplotlib, scipy

# 3. Reference repos (Phase 3+ needs these)
#    see refs/README.md for the five clone commands

# 4. Data: download Tardis.dev free first-of-month BTCUSDT L2+trades, then
python scripts/p0_convert.py    # → data/*.npz

# 5. Build the preprint PDF (pandoc + tectonic; figures from experiments/)
make paper                      # → paper/paper.pdf
```

Hardware target: Apple M2, 8 GB RAM. Budget: $0 (free Tardis.dev data + Kaggle free-tier GPU for Phase 3).

## License

MIT (`core/`). Reference repositories under `refs/` retain their own licenses.
