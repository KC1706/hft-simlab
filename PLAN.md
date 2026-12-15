# HFT-SimLab — Master Plan

**Objective (one sentence):** Build a market simulator whose backtest PnL provably matches reality —
and measure exactly which realism components (queue model, latency model, impact feedback) close
that gap, by how much. The measurement itself is the publishable research contribution.

> **CURRENT STATUS (2026-12-15) — publication pivot; Steps 1–6 ALL DONE + TESTED. Roadmap complete; next is P6.3 (multi-day Databento MBO, needs data budget) + arXiv/workshop submission.**
> After a 3-reviewer audit, the paper is reframed (the crypto-L2 metric is degenerate, Entry 19): the
> contribution is now an **open ablatable simulator + a strategy-dependent PnL-sensitivity
> decomposition + a named L2 no-go result + one properly reconstructed L3 equity anchor** (P6.2 done
> right: order-ID FIFO true fills, equity rebate accounting, at-the-touch maker). The generative
> model is demoted to an appendix. **Active work plan + resume state:** `docs/JOURNAL.md` Entry 22 and
> `~/.claude-work/plans/path-b-add-valiant-deer-of-2abbfb4e-....md`.
> **Step 1** (ablation hardening + figures) is COMPLETE/COMMITTED/TESTED — 100-seed sweep on disk
> (`results.parquet`/`results_dayB.parquet` grid 1000 + `results_gridsweep.parquet`; **do NOT re-run —
> ~1.5–2 h**); FIG-9/FIG-9b/TAB-1 rendered; `feat(p4)` b537f54 + `docs(p4)` 046bd63.
> **Step 2** (reframe + claims-audit, pure writing) is COMPLETE/COMMITTED (`1bf21e8`) — retitled to
> *"Which Backtest Assumption Costs You Most?"*; abstract/§1 reframed to the four contributions;
> fill-model prose audited to the shipped **P(fill | side, queue fraction)** single-1 s memoryless
> model; L2 no-go promoted to a named §4 result; Entry 22.
> **Step 3** (L3 part 1: equity-correct parameterized backtest + LOBSTER converter) is COMPLETE +
> COMMITTED + TESTED (`feat(p6.2)` ac5e502) — `scripts/p6_lobster_convert.py` emits trades (visible
> `ival==4`, aggressor = opposite of direction) + per-order `fval`; `backtest.rs` parameterized
> (`--instrument crypto|equity`, `Fee::{Rate,PerShare}`, at-the-touch quoting, $-scaled PnL), crypto
> byte-identical to the committed parquet; `--fill-table` runtime loader. User confirmed the naive
> AAPL run (4395 fills, −$13,635.50, −$879 rebate); Entry 23.
> **Step 4** (L3 part 2: `true_fill` order-ID FIFO fills → independent `PnL_real`) is COMPLETE +
> COMMITTED + TESTED — `core/src/true_fill.rs` (engine + driver + 7 tests) +
> `core/src/bin/true_fill.rs`; replays LOBSTER `order_id`/`ival`/`fval` into a per-order FIFO book,
> injects an at-the-touch maker, fills it from true queue position (partial fills), logs markout
> (+1 s/+10 s) and an `in_window` contamination flag. Two arms (true-FIFO + naive trade-through) share
> book/clock/quote-price, each gated on its own inventory, both zero-latency. **39 cargo tests pass.**
> On AAPL 2012-06-21 (grid 1 s): `PnL_naive=−$13,678` vs `PnL_real=−$150` (all) / **+$3,982
> (in-window headline)** → **g(naive)=$13.5k–17.7k, a measured non-zero gap** (the §4 escape);
> `in_window_frac=0.872`; naive fills 4,439 vs real 281 (naive overfills ~16×). Byte-exact regression:
> `true_fill --match-backtest` naive PnL = −13635.500000, identical to the committed backtest naive
> row. Figure data logged: `experiments/figures/p6_true_fill.py` → `experiments/data/p6/true_fill.parquet`
> (+ summary.json) for FIG-11. Entry 24 + DRAFT §6 methods + FIGURES.md FIG-11 written.
> **Manual test (PLAN P6.2) PASSED** — hand-traced the first in-window real fill row-for-row against
> `data/lobster_sample/AAPL_2012-06-21_34200000_57600000_message_10.csv`: our bid at 5854900 had
> exactly order 16914630 (100 sh, submitted 34208.483) ahead; its execution at 34209.780716781
> drained the queue and the subsequent sweep (42+40+18) filled our 100-lot — matching the per-fill
> output exactly. Committed via `feat(p6.2): true order-ID FIFO fills + independent PnL_real`
> (no Claude attribution).
> **Step 5** (L3 part 3: the three-way anchor result) is COMPLETE + TESTED (pending commit + manual
> test) — JOURNAL Entry 25, DRAFT §6 results (v2), FIG-11. Added to `true_fill` (additive, default-off;
> committed Entry-24 run byte-identical, 39 cargo tests pass): a calibrated `+fill` third arm
> (`--fill-table`+`--seed`, same `queue_frac=depth/(depth+lot)` + `schedule_fill_time` exp-hazard +
> `Xor64` as `backtest.rs`), `--quote-window A-B` (ms-since-midnight quoting gate, book warmed from the
> open), and `--emit-labels` (FIFO fill labeler). Chain: `scripts/p6_fill_calibrate_aapl.py`
> (morning, in-window, FIFO labels → isotonic `P(fill|queue_frac)`) → `p25 --emit-runtime
> data/aapl_fill_table.txt` → `experiments/figures/p6_l3_anchor.py` (afternoon out-of-sample, 32 seeds,
> 15-min **equity-increment block bootstrap**). **Result (AAPL 2012-06-21 afternoon):**
> PnL_naive=−$7,232, PnL_+fill=+$3,003 (seed sd $1,762), PnL_real(in-window)=+$719 →
> **g(naive)=$7,950 [CI $4.0k–12.1k] CLOSES to g(+fill)=$2,284 [CI $0.1k–7.6k], block-bootstrap
> P=0.98** — the first measured error-*reduction* in the project. Honesty rails held (in-window
> headline/selection bias = low power; operating-point calibration; report-whichever-regime). Figure
> `experiments/p6_l3_anchor.png`; data (gitignored, regenerable) `data/aapl_fill_table.txt` +
> `experiments/data/p6/{aapl_fill_labels,aapl_fill_model,l3_anchor,l3_anchor_summary}.*`.
> **Step 6** (P5 final assembly) is COMPLETE + TESTED — JOURNAL Entry 26. `DRAFT.md` §7 written as prose
> + reproducibility statement; `paper_clean.md` re-synced to the real Step 3–5 results (abstract headline,
> real §4/§5, new §6 L3-anchor with FIG-11, §7, generative model → Appendix A); `make paper` target added
> (`pandoc` + `tectonic`, STIX Two fonts + `paper/preamble.tex` for Unicode math) → `paper/paper.pdf`
> (12pp single-column ≈ 7pp two-column ACM; 7 data figures embedded; zero missing-glyph warnings). The
> ~8pp "budget" is met in the venue's two-column format; single-column is kept as the pre-ACM-conversion
> preprint (two-column conversion is deferred to submission per DRAFT.md). `data/aapl_2012-06-21.npz` is
> regenerable via the converter command in JOURNAL Entry 23 (gitignored).
> **Roadmap complete. Remaining is outside the simulator build:** P6.3 multi-day Databento MBO replication
> (the one item needing a data budget) and the arXiv endorsement + ICAIF-workshop submission.

**Working protocol (non-negotiable):**
1. Claude implements a step.
2. Claude writes a journal entry in `docs/JOURNAL.md`: what was done, the theory behind it,
   which paper/book chapter it comes from and how exactly it was used.
3. In the same session, the matching section of `paper/DRAFT.md` gets its academic-voice
   draft (parallel paper track — section mapping lives inside DRAFT.md).
4. The user runs the **manual test** for that step and confirms understanding.
5. Only then does work proceed to the next step.

**Hardware budget:** Apple M2, 8 GB RAM, ~24 GB free disk. Everything below fits.
**Money budget:** $0. Data = Tardis.dev free first-of-month CSVs + self-recorded websocket feeds.
Heavy GPU training (Phase 3 only) = Kaggle free tier (30 GPU-h/week).

---

## Reference repos (in `refs/`, shallow clones — read/copy from these, never edit them)

| Repo | What we take from it |
|---|---|
| `refs/hftbacktest` | **Our base.** Rust backtesting core: L2/L3 book reconstruction (`hftbacktest/src/backtest/data/`), queue models (`models/queue.rs`), latency models (`models/latency.rs`), exchange processors (`proc/*.rs`), Tardis/Binance data tooling (`collector/`, `examples/Data Preparation.ipynb`) |
| `refs/DeepMarket` | Official TRADES code: diffusion-transformer LOB generator (Phase 3) |
| `refs/abides-jpmc-public` | ABIDES: agent-based NASDAQ-like exchange + ABIDES-Gym RL wrapper (Phases 3–4) |
| `refs/LOBCAST` | Deep-learning LOB prediction baselines + LOB preprocessing patterns |
| `refs/liquibook` | Clean C++ matching-engine design reference for the Phase 1 warm-up |

## Paper map (which paper powers which step)

| Paper | Used in | What it gives us |
|---|---|---|
| Bridging the Reality Gap in LOB Simulation — arXiv 2603.24137 | P2.3, P2.4, P4 | The master recipe: project/estimate/validate/adapt; latency-race timing; power-law feedback kernel |
| Fill Probabilities in a LOB with State-Dependent Dynamics — arXiv 2403.02572 | P2.2 | How to estimate fill probability conditional on queue position + market state |
| Moallemi & Yuan, Queue Position Valuation | P2.2 | Why queue position has economic value; adverse-selection vs spread-capture decomposition |
| Unified theory of order flow, impact, volatility — arXiv 2601.23172 | P2.4 | Core-flow vs reaction-flow Hawkes decomposition; impact consistency checks |
| TRADES — arXiv 2502.07071 (+ `refs/DeepMarket`) | P3 | Diffusion-transformer architecture for generating realistic LOB event streams |
| DiffLOB — arXiv 2602.03776 | P3 (stretch) | Regime-conditioned counterfactual generation |
| TradeFM — arXiv 2602.23784 (PDF already in HFT folder) | P3 | Scale-invariant features, universal tokenization of trade flow |
| Attn-LOB MM — arXiv 2305.15821; Hawkes MM — arXiv 2207.09951 | P4 | RL market-maker baselines (action space, reward shaping) |
| Books on hand: Bouchaud *Trades, Quotes & Prices* (propagator/impact), Hasbrouck (microstructure econometrics), Cartea (optimal MM math), Harris (market mechanics) | throughout | Theory backbone — journal entries cite specific chapters |

---

## Phase 0 — Environment + first working backtest (~1 week)

**P0.1 Install Rust toolchain** (`rustup`, free), create `uv`-managed Python env.
**P0.2 Get data:** download Tardis.dev free first-of-month incremental L2 + trades CSVs
(Binance Futures BTCUSDT + one mid-cap alt for contrast); convert to hftbacktest `.npz` format
using their Data Preparation tooling. Start the self-recording websocket collector
(`refs/hftbacktest/collector`) so our own dataset accumulates from day one.
**P0.3 Run hftbacktest's example market-making backtest** end-to-end on that day of data.
- *Concepts taught:* market-by-price vs market-by-order feeds; incremental book updates vs
  snapshots; why tick data ≠ bar data; the anatomy of one backtest event loop.
- **Manual test (you):** run the example notebook, see a PnL curve, change one strategy
  parameter (spread width), rerun, observe the PnL change. Confirms toolchain + data pipeline work.

## Phase 1 — Foundations: build your own book + replay (warm-up, ~2–3 weeks)

**P1.1 Write a minimal L2 order book in Rust from scratch** (in `core/`): apply incremental
depth updates, maintain best bid/ask, depth arrays, detect crossed/locked books.
**P1.2 Replay harness:** stream a full day through it; assert book state consistency
(sequence numbers, no negative volumes); benchmark events/sec vs hftbacktest's reader.
**P1.3 Microstructure measurement notebook:** from your replayed book compute spread
distribution, depth profiles, order-flow imbalance, trade signature plots, autocorrelation
of returns and of signed order flow.
- *Concepts taught:* price-time priority; tick size and large-tick vs small-tick assets;
  stylized facts (fat tails, vol clustering, long-memory order flow — Bouchaud ch. on
  order-flow correlations); OFI as the workhorse microstructure signal.
- **Manual test (you):** pick 3 random timestamps; verify my book's top-5 levels exactly match
  hftbacktest's reconstruction at the same timestamps. Run the measurement notebook and
  visually check the stylized facts against the textbook plots.
- *Deliverable doubles as:* the "built an order book from scratch" portfolio piece +
  benchmark writeup.

## Phase 2 — The realism layer (the heart, ~4–6 weeks)

**P2.1 Read and document hftbacktest's existing models** (`models/queue.rs` — RiskAdverse,
probability queue models; `models/latency.rs` — constant/intp latency). Journal entry maps
each to its assumption and failure mode.
**P2.2 Calibrated fill-probability / queue model.** Estimate empirical fill curves from data:
for orders at queue position q with market state s (spread, imbalance, volatility), what is
P(fill within τ)? Implement as a new `QueueModel` in our fork; validate against *observed*
fills in L3-style data (Bybit provides order-level detail on some feeds; else infer from
trade prints vs book).
- *Papers:* arXiv 2403.02572 (estimation method), Moallemi-Yuan (interpretation).
**P2.3 Calibrated latency model with race dynamics.** Estimate the distribution of
feed→action→exchange round-trip from our recorded data timestamps; implement latency-race
clustering (the Reality Gap paper's finding: event-timing mode at exchange round-trip latency
= everyone reacting to the same trigger). New `LatencyModel` that samples from the fitted
distribution, with a race mode around signal events.
**P2.4 Market-impact feedback kernel.** The big one: replay no longer ignores us. Our filled
volume feeds a propagator: G(t) ~ power-law decay (Bouchaud propagator model — *Trades,
Quotes & Prices* part on impact), shifting subsequent simulated book prices; calibrate decay
exponent and amplitude from public impact estimates + our data; verify square-root impact law
and post-trade reversion emerge.
- *Papers:* Reality Gap recipe (arXiv 2603.24137), unified theory (arXiv 2601.23172) for
  consistency checks.
- **Manual tests (you), one per step:** (2.2) compare predicted vs realized fill rates on a
  held-out day — calibration plot should hug the diagonal; (2.3) histogram of simulated
  reaction times vs recorded ones; (2.4) run a buy-program strategy, plot impact during
  execution and reversion after — shapes must match the textbook curves.

## Phase 3 — Generative counterfactual market (~4 weeks, GPU on Kaggle free tier)

**P3.1 Adapt DeepMarket/TRADES** to our crypto data format; scope model to ~5–15 M params.
**P3.2 Train on Kaggle** (free 30 GPU-h/wk); run inference locally on M2 (MPS).
**P3.3 Stylized-fact validation suite:** generated streams must reproduce fat tails, vol
clustering, OFI autocorrelation, spread distribution — quantified (KS distances), not eyeballed.
**P3.4 Couple generator to the simulator:** market events come from the model *conditioned on
our order flow* → a market that reacts to us beyond the parametric kernel of P2.4.
- *Papers:* TRADES, DiffLOB, TradeFM tokenization ideas.
- **Manual test (you):** side-by-side dashboards — real day vs generated day; you should
  *not* be able to tell which is which from the stylized-fact panels.

## Phase 4 — Agent + the ablation experiment (the paper, ~4 weeks)

**P4.1 RL market maker** (small policy net, CPU-trainable) in our sim via a Gym-style wrapper
(pattern from ABIDES-Gym); baselines from Attn-LOB / Hawkes MM papers; also 2–3 simple
parametric strategies (fixed-offset MM, OFI-momentum taker) as non-RL test subjects.
**P4.2 Ablation harness:** run every strategy under simulator configs
{naive fills, +queue model, +latency model, +impact kernel, +generative market} × symbols × days.
**P4.3 Sim-to-real protocol:** calibrate on past days → simulate held-out future days →
compare to actual replay of those days → report PnL-gap distribution per config.
**The headline number:** marginal reduction in backtest error per realism component.
- **Manual test (you):** reproduce the full ablation table from one command
  (`make ablation`), spot-check three cells, confirm statistical significance tests run.

## Phase 6 — L3 ground-truth re-scope (NASDAQ equities, promoted from stretch goal 2026-10-12)

**Why:** the pre-registered sim-to-real metric is degenerate on crypto L2 — `PnL_real` had to be
*defined* as the naive-fill proxy, so `g(naive)=0` by construction and "realism closes the gap"
cannot be claimed (see JOURNAL Entry 19 / §4 amendment). The only fix is an *independent* ground
truth = true queue positions, which needs order-level **L3** data. Binance has no public L3, so we
switch the empirical asset to **NASDAQ equities via LOBSTER** (message-level ITCH reconstruction).
Spend only after the pipeline is proven on the free sample.

**P6.1 ITCH convert adapter** ($0, free LOBSTER sample — AAPL 2012-06-21, level 10):
LOBSTER message+orderbook CSV → our `.npz`. **Validate the Rust LOB reconstructs the book
bit-exact against LOBSTER's own orderbook file, row-for-row (0 mismatches).**
**P6.2 True queue-position fills** ($0, same sample): use message events + order references to
compute a passive order's *actual* fills → a genuine `PnL_real`. Metric is now non-degenerate.
**P6.3 Buy minimal data + re-run** (**$ — flag exact cost before purchase**): vendor LOCKED =
**Databento MBO (`XNAS.ITCH`)** — chosen over LOBSTER because the level-10 LOBSTER message stream
is incomplete (silent-entry orders, Entry 20); MBO is the full order-by-order feed with `Fill`
records carrying the resting `order_id` (true queue ground truth) and a full-depth seed snapshot.
$125 free signup credit; ~$0.40/GB uncompressed; always `metadata.get_cost` before a pull; a
minimal set (few tickers × 2 days incl. held-out) likely fits the credit. Re-calibrate
fill/latency/impact for equities, re-run the ablation with real ground truth → real gap-closing
numbers + out-of-sample replication.
- **Manual test (you):** P6.1 book-parity script prints 0 mismatches vs LOBSTER orderbook;
  P6.2 a known passive order's fills match hand-traced message log.

Carry-over: Rust LOB, replay, ablation harness, bootstrap-CI machinery all reused; only the data
adapter + model calibration are asset-specific. Crypto Day A/B become a cross-asset L2 appendix
(or cut). **Paper becomes a NASDAQ-equities study.**

## Phase 5 — Write-up & release (~2–3 weeks, now follows Phase 6)

arXiv preprint (q-fin.TR, endorsement via authors we build on) → open-source release with
docs → ICAIF workshop submission (deadlines late 2026) → upstream PR of the impact-feedback
model to hftbacktest for public credibility. §4/§5 rewritten around real L3 gap-closing (the
degeneracy amendment is dropped once P6.2 lands).

---

## Repo layout (ours)

```
hft-simlab/
├── PLAN.md            ← this file
├── CLAUDE.md          ← working protocol for every session
├── docs/JOURNAL.md    ← the learning journal (theory + papers + what changed)
├── refs/              ← read-only reference clones
├── data/              ← raw + converted market data (zstd-compressed, ~5 GB cap)
├── core/              ← Phase 1: our own Rust book + replay
├── simlab/            ← Phase 2+: our fork/extension of hftbacktest
├── genmarket/         ← Phase 3: TRADES adaptation
├── experiments/       ← Phase 4: ablation configs + results + analysis notebooks
└── paper/             ← Phase 5
```

## Risk register (honest)

- **8 GB RAM:** Phase 3 model must stay small; mitigated by Kaggle training + local inference.
- **Disk 24 GB:** cap data at ~5 GB compressed; rotate raw recordings after conversion.
- **L3 data scarcity in crypto:** CONFIRMED to be fatal for the gap claim on L2 (metric degenerate)
  — resolved by promoting the equities/LOBSTER L3 path to active Phase 6 (2026-10-12).
- **Scope creep:** DiffLOB conditioning remains a stretch goal — cut first. Equities (LOBSTER) is
  no longer a stretch goal; it is now the primary empirical asset (Phase 6).
