# Figure & Diagram Specifications

Every figure the paper needs, specified in full detail BEFORE the data exists — so each phase
knows exactly what artifacts it must produce, and no experiment gets run twice for plotting.
Convention: `FIG-<n>` referenced from `DRAFT.md` as `[FIG-n]`. Each spec has: purpose, exact
visual content, data source (which phase produces it), draft caption, and design notes.
Status: ◻ not produced · ◐ data exists, plot drafted · ✓ camera-ready.

> **Placed in the preprint (Step 6, 2026-12-15).** Seven rendered data figures are embedded in
> `paper/paper.pdf` via `make paper`: FIG-10/`p13_stylized_facts` (§3.1), the `p0_baseline_equity`
> baseline (§3.1), FIG-4/`p22_fill_curves`+`p22_reliability` (§3.2), FIG-5/`p23_latency_*` (§3.3),
> FIG-6/`p24_*` (§3.4), FIG-9/`p4_waterfall` (§5), and **FIG-11/`p6_l3_anchor` (§6)**. The schematic
> figures (FIG-1/2/3/8) remain ◻ and are left as placeholders for the ACM-template conversion at
> submission time.

---

## FIG-1 ◻ — System architecture / the ablatable simulation stack
**Section:** 3 (opening figure) · **Produced by:** drawn manually (diagrams.net/TikZ), Phase 2
**Purpose:** One-glance understanding of the whole system and of what "ablatable" means.
**Content (block diagram, left→right data flow):**
- Left: cylinder "Recorded L2 feed + trades (Tardis / own collector)" → "Book reconstruction".
- Center: "Event-driven simulator core" box containing FOUR stacked plug-in slots, each drawn
  with an explicit ON/OFF toggle switch icon: (a) Queue/fill model, (b) Latency model,
  (c) Impact-feedback kernel, (d) Generative order flow. Each slot annotated with its paper
  (2403.02572 / 2603.24137 / 2601.23172+Bouchaud / 2502.07071).
- Right: "Strategy under test (MM / taker / RL)" → "PnL ledger".
- Bottom rail: "Real replay of held-out days" → comparator node "Δ = sim PnL − real PnL"
  feeding the ablation table. This rail is the experiment's punchline — make it visually
  distinct (dashed, accent color).
**Caption draft:** "Architecture of the simulation stack. Each realism component is
independently calibrated and independently removable; the sim-to-real comparator (bottom)
measures the PnL-prediction error of every configuration against held-out real replay."
**Design notes:** single-column width; max ~10 boxes total; toggles are the key visual idea.

## FIG-2 ◻ — The four lies of naive backtesting (didactic schematic)
**Section:** 1 or 2 · **Produced by:** drawn manually, can be made early (Phase 1)
**Purpose:** Make the gap mechanisms visceral for non-microstructure readers; this is the
figure people screenshot.
**Content:** 2×2 panel grid of mini-schematics, one per lie:
- (a) *Fill lie:* price-level box with a FIFO queue of small order rectangles; "you" highlighted
  at the back; arrow shows price touching the level, consuming only the front of the queue,
  then retreating. Naive backtest verdict "FILLED ✓" vs reality "NOT FILLED ✗" stamped on top.
- (b) *Latency lie:* timeline with two book snapshots; signal observed at t, order lands at
  t+δ into a visibly different book (best level gone). Annotate δ with "feed + order latency".
- (c) *Impact lie:* mid-price path flat in replay vs the same path bending against a buy
  program in reality; shaded area = execution window.
- (d) *Feedback lie:* quotes on opposite side widening/pulling in response to "your" order;
  replay shows them frozen.
**Caption draft:** "Four mechanisms by which naive replay backtests misstate performance:
(a) queue-position-blind fills, (b) zero-latency action, (c) absent market impact,
(d) absent counterparty reaction. Sections 3.2–3.5 instrument each mechanism."
**Design notes:** consistent icon language across panels; no real data needed — pure schematic.

## FIG-3 ◻ — LOB mechanics + queue position primer (likely appendix or cut)
**Section:** 2/appendix · **Produced by:** drawn manually
**Content:** classic two-sided book ladder (bids green left, asks red right, volume bars per
price), spread/mid annotated; inset zoom of one bid level showing FIFO queue with arrival-time
ordering and "queue position q" marker.
**Caption draft:** "Limit order book structure and intra-level FIFO queue. An order's fill
hazard depends on both its price level and its position q within the level."
**Design notes:** only include if reviewer audience needs it (workshop: yes, ICAIF main: cut).

## FIG-4 ◐ — Fill-probability calibration (the P2.2 money plot) — data produced 2026-06-13
**Section:** 3.2 · **Produced by:** Phase 2.2 validation run
**Content:** two panels.
- (a) Empirical fill curves: x = queue position ahead (normalized by level volume), y =
  P(fill within τ) for τ ∈ {1s, 10s, 60s}, one line each, with 95% CI bands; overlaid dashed
  lines = our fitted model. Optionally split by spread state (1-tick vs >1-tick) as line styles.
- (b) Reliability diagram on a HELD-OUT day: x = model-predicted fill prob (binned deciles),
  y = realized fill frequency; identity diagonal; point size = bin count; report ECE
  (expected calibration error) in the corner.
**Caption draft:** "(a) Empirical fill probability vs normalized queue position with fitted
model. (b) Out-of-sample calibration: predicted vs realized fill rates hug the diagonal
(ECE = X.XX). Estimation follows arXiv 2403.02572 adapted to public L2 crypto feeds."
**Data to log during P2.2:** per simulated order: queue fraction (q/Q), side, spread in ticks,
predicted p, realized outcome under both the trade-only and any-decrease criteria, τ. (The fitted
model keys on side and queue fraction only — spread is logged but ~degenerate at one tick; no
volatility/OFI state is computed.) Store as parquet so the figure regenerates from one script.

## FIG-5 ◐ — Latency distribution and race mode (the P2.3 evidence) — data produced 2026-06-13
**Section:** 3.3 · **Produced by:** Phase 2.3 calibration
**Content:** two panels.
- (a) Histogram (log y) of inter-event reaction times around trigger events (large trades /
  best-level changes) measured from recorded feed timestamps; annotate the mode at exchange
  round-trip latency with a vertical line + label "race mode" (the 2603.24137 signature).
- (b) QQ-plot or overlaid density: recorded reaction-time distribution vs our fitted latency
  model samples — shows the model reproduces both the race mode and the heavy tail.
**Caption draft:** "(a) Reaction-time distribution around trigger events exhibits a pronounced
mode at exchange round-trip latency, consistent with simultaneous reactions and latency races
(cf. arXiv 2603.24137). (b) Our fitted latency model reproduces both the race mode and tail."
**Data to log during P2.3:** trigger-event timestamps, subsequent event timestamps, venue,
symbol — raw inter-arrival table.

## FIG-6 ◐ — Impact and reversion (the P2.4 money plot) — data produced 2026-06-13
**Section:** 3.4 · **Produced by:** Phase 2.4 validation
**Content:** two panels.
- (a) Average mid-price trajectory (in spreads or bps) around a standardized simulated buy
  program: shaded execution window, rise during execution (concave), partial post-trade
  reversion after; three lines: naive replay (flat — the lie), our kernel, and the
  empirical/literature reference shape.
- (b) Peak impact vs participation/size on log-log axes with fitted slope ≈ 0.5 annotated
  (square-root law check); points = simulated programs of varying size.
**Caption draft:** "(a) Simulated execution exhibits concave impact and post-trade reversion
under the calibrated power-law propagator (Bouchaud et al.); naive replay shows none.
(b) Peak impact scales ≈ √size, matching the empirical square-root law."
**Data to log during P2.4:** per synthetic program: size, schedule, mid path ±5 min, kernel
params used.

## FIG-7 ◻ — Stylized-facts panel: real vs generated market (Phase 3 gate)
**Section:** 3.5 · **Produced by:** Phase 3.3 validation suite
**Content:** 2×3 grid, each cell overlaying REAL (solid) vs GENERATED (dashed) for one
stylized fact: (a) 1s-return distribution, log-density, fat tails visible; (b) autocorrelation
of returns (≈0 beyond lag 1); (c) autocorrelation of |returns| (slow decay = vol clustering);
(d) autocorrelation of signed order flow (long memory, log-log); (e) spread distribution;
(f) average book-depth profile by level. Each cell prints its KS distance / relevant statistic.
**Caption draft:** "Generated order flow (TRADES-style model, arXiv 2502.07071, retrained on
crypto L2) reproduces the six target stylized facts of the real feed; quantitative distances
in each panel."
**Data to log during P3.3:** the validation suite must dump every statistic to parquet —
figure is a pure rendering of the suite's output.

## FIG-8 ◻ — Sim-to-real experimental protocol (design diagram)
**Section:** 4 · **Produced by:** drawn manually during Phase 4 setup
**Content:** horizontal calendar/timeline: calibration window (days 1..k, shaded) →
embargo gap → held-out evaluation days (k+e..n, hatched — "never touched during development");
below it, the evaluation loop as arrows: {simulator config c × strategy s × day d} →
sim PnL_csd vs real-replay PnL_sd → error metric ε_csd → aggregation into the ablation table.
**Caption draft:** "Evaluation protocol. Models are calibrated on past days only; PnL
prediction error is measured on embargoed held-out days, per simulator configuration,
strategy, and symbol."
**Design notes:** this figure pre-registers the design — draw it BEFORE running Phase 4.

## FIG-9 ◐ — THE HEADLINE: PnL across the realism ablation (sensitivity waterfall)
**Section:** 5 · **Produced by:** `experiments/figures/p4_ablation_figs.py` (reads the committed
`experiments/ablation/results.parquet` + `results_dayB.parquet`).
**Reframed (post-degeneracy, post-review):** this is NOT a "prediction-error reduction" plot — on
crypto L2 the naive-fill proxy *is* the ground truth (`g(naive)=0` by construction, Entry 19), so
there is no error to reduce. FIG-9 instead shows how backtested PnL *moves* as each realism
component switches on — a *sensitivity* decomposition. Four configs only (no 5th `+generative`:
scale ceiling, Entry 17).
**Content:** 2×3 grid, one panel per subject (mm ½∈{20,40,60,80}, ofi-taker, rl-mm). x =
`naive → +fill → +fill+latency → +fill+latency+impact`; y = backtested PnL (USDT). Two series
overlaid per panel — **Day A (calibration, #0072B2)** and **Day B (held-out, #D55E00)** — markers +
line, with a 5–95th-percentile **seed-dispersion band**. Dotted grey zero line. **Decision grid =
1000 ms** (matches the 1 s fill-calibration horizon; the committed Day A/B analysis is at this grid).
**Companion — FIG-9b (`p4_gridsweep.png`):** fill-correction ΔPnL vs decision grid (log x, grids
{100,250,500,1000,2000} ms, Day A), one line per subject, vertical marker at the 1000 ms headline —
the reviewer-requested sensitivity check (the fill effect grows as the grid shrinks; the Day-A
wide-maker sign is grid-dependent, stated as such).
**Caption draft:** "Backtested PnL across the realism ablation (grid 1000 ms; band = 5–95th pct over
simulator seeds). Each component's effect is strategy-dependent: the fill model dominates for makers,
is exactly zero for the taker, and its Day-A wide-maker sign does not transfer to Day B. CIs are
seed-level on one day, not a generalization CI (§4)."
**Data:** `experiments/ablation/results.parquet` (Day A) + `results_dayB.parquet` (Day B), both with
a `grid_ms` column; `results_gridsweep.parquet` for FIG-9b. Regenerates from one script.

## FIG-10 ◐ — Dataset stylized-facts panel (the P1.3 baseline)
**Section:** 3.1 (or appendix data description) · **Produced by:** Phase 1.3 — DONE 2026-06-13
**Purpose:** establish that the evaluation data exhibits the standard microstructure
stylized facts (so later claims aren't artifacts of a weird dataset), and fix the project's
measurement conventions. Doubles as the REAL-side reference for FIG-7.
**Content:** 2×3 grid: (a) spread distribution, log-y (P(1 tick)=0.999 — large-tick regime);
(b) average depth profile, top-10 levels per side; (c) standardized 1s-return log-density vs
N(0,1) (excess kurtosis ≈ 108); (d) ACF of returns vs |returns| to 300 s (vol clustering);
(e) trade-sign ACF, log-log, with power-law fit (slope ≈ −0.63 — long-memory flow);
(f) response function R(τ) = E[sign·Δmid(τ)] to 60 s, log-x. Stats also saved to
`experiments/data/p13/stats.json`, incl. OFI→return regression (β=0.94 ticks/u, R²=0.48 @1s).
**Caption draft:** "Stylized facts of the BTCUSDT-perp evaluation data (2026-05-01): pinned
one-tick spread, fat-tailed returns, volatility clustering, long-memory order flow, and a
concave trade-response function — the targets the generative market of §3.5 must reproduce."
**Data:** `experiments/data/p13/{samples,trades}.parquet` (100 ms grid + full trade tape);
regenerates via `experiments/figures/p13_stylized_facts.py`. FIG-7 reuses these as its
solid/"real" lines.

## TAB-1 ◐ — Marginal-effect table (centerpiece table, pairs with FIG-9)
**Section:** 5 · **Produced by:** `experiments/figures/p4_ablation_figs.py` →
`paper/tab1_ablation.md` + `.csv`.
**Reframed:** rows = (subject × component ∈ {fill, latency, impact}) × day ∈ {A, B}; columns =
marginal **ΔPnL** (USDT) that the component applies to the previous config, its **95% BCa bootstrap
CI**, the **Benjamini-Hochberg-corrected** p-value across all component tests, and a sig flag.
**Honesty notes baked into the table footnote:** CIs are a seed-level Monte-Carlo bootstrap on ONE
day (not a generalization CI); at `naive→+fill` the naive arm is deterministic so that CI is a
one-sample CI on `+fill`; the taker's fill/latency effects are exact (deterministic) zeros. One
command regenerates it from the committed parquet.

## FIG-11 ◑ — THE L3 EQUITY ANCHOR: naive vs calibrated +fill vs true order-ID FIFO fills (the §4 escape)
**Section:** 6 · **Produced by:** `experiments/figures/p6_l3_anchor.py` (Step 5) — RENDERED. It runs
`true_fill --quote-window <afternoon>` for the naive+real arms and across 32 seeds with
`--fill-table data/aapl_fill_table.txt` for the calibrated `+fill` arm, then block-bootstraps the gaps.
Outputs: `experiments/p6_l3_anchor.png`, `experiments/data/p6/l3_anchor.parquet` +
`l3_anchor_summary.json`. (Step-4 `true_fill.parquet` remains the full-day record; Step 5 evaluates the
afternoon out-of-sample slice.)
**Result (AAPL 2012-06-21, afternoon):** PnL_naive=−$7,232, PnL_+fill=+$3,003 (seed s.d. $1,762),
PnL_real(in-window)=+$719 → **g(naive)=$7,950 [CI $4.0k–12.1k] falls to g(+fill)=$2,284 [CI $0.1k–7.6k];
gap CLOSES, block-bootstrap P=0.98.** Fills: naive 2,425 / +fill 57 / real 175.
**Prior single-arm plan (superseded, kept for provenance):** read only the committed
`true_fill.parquet` + `true_fill_summary.json`.
**Data LOGGED IN STEP 4 (do not re-run the binary to plot):** `experiments/figures/p6_true_fill.py` →
`experiments/data/p6/true_fill.parquet` — one tidy per-fill row for BOTH arms, columns
`rule∈{real,naive}, fill_ts, side, tick, price, shares, mid_at_fill, markout_1s, markout_10s,
shares_ahead_at_place, in_window` — plus `true_fill_summary.json`
(`pnl_naive, pnl_real_all, pnl_real_inwindow, g_naive_all, g_naive_inwindow, n_fills_real,
n_fills_naive, in_window_frac, mean_markout_1s/10s, fifo_violations`). AAPL 2012-06-21, grid 1 s.
**Purpose:** show that where an *independent* ground truth exists (L3 true queue position),
`g(naive) = |PnL_naive − PnL_real|` is a **measured, non-zero** number — not the identity `g(naive)≡0`
that §4 proves on crypto L2. This is the single figure that discharges contribution #4.
**Content (planned, Step 5):** (a) a PnL bar/waterfall — `PnL_naive`, `PnL_real(all)`,
`PnL_real(in-window headline)` — with the in-window `g(naive)` block-bootstrap CI annotated; (b) a
markout panel: mean signed mid move at +1 s/+10 s for naive vs real fills (adverse selection — the
naive proxy's cheap fills are the ones a real queue denies); (c) a small inset: fill count naive vs
real and `in_window_frac`, making the 16×-overfill of the naive proxy visible.
**Caption draft (to finalize in Step 5):** "The L3 equity anchor (NASDAQ AAPL, 2012-06-21). A naive
trade-through backtest predicts PnL_naive; true order-ID FIFO fills give PnL_real, an independent
ground truth. Their gap g(naive) is a measured quantity (headline: in-window fills only; band = block
bootstrap). The naive proxy fills ≈16× more often and those fills are adversely selected (markout
panel), which the true queue denies."
**Honesty notes baked into caption/footnote:** in-window is the headline (contaminated fills are
optimistic); the in-window subset is selection-biased toward small-queue states so a small clean gap
is low power, not degeneracy; `PnL_real` is zero-latency; `fifo_violations` is a level-10
reconstruction diagnostic, not a PnL error. (All established in Entry 24 / DRAFT §6.)
**Color:** naive = grey (baseline), real = dark/solid, in-window-real = accent. Grayscale-safe.

---

## Production rules
- Every data figure regenerates from a single script in `experiments/figures/` reading logged
  parquet — no hand-edited plots, ever (reproducibility is a stated contribution).
- Log the figure's raw data DURING the phase (specs above say what to log) — never re-run
  experiments for plotting.
- Schematics (FIG-1,2,3,8) live as editable sources (`.drawio`/`.tex`) in `paper/figs-src/`.
- Color scheme: real data = solid/dark, simulated = dashed/accent, naive baseline = grey.
  Color-blind-safe palette; all panels readable in grayscale print.
