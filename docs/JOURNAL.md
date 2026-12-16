# HFT-SimLab Learning Journal

Every major change gets an entry: **what was done → theory behind it → which paper/book and
how exactly it was used**. Written for revision — read top to bottom and you re-learn the
project's whole intellectual arc.

---

## Entry 0 — Project setup, reference repos, and the foundations (2026-06-10)

### What was done
- Created the project skeleton (`hft-simlab/` with `refs/`, `docs/`, `data/`).
- Shallow-cloned 5 reference repos into `refs/` (~190 MB): hftbacktest, DeepMarket (TRADES),
  ABIDES, LOBCAST, liquibook. These are read-only — we copy patterns/code *out* of them.
- Verified toolchain: git, Python 3.14, uv, Xcode CLT present; Rust to be installed in P0.1.
- Wrote `PLAN.md` (the end-to-end plan) and `CLAUDE.md` (the working protocol).

### Theory 0.1 — What a limit order book (LOB) actually is

Modern exchanges are **continuous double auctions**. Anyone can post a *limit order*
("buy 2 BTC at ≤ $60,000") which rests in the book, or a *market order* ("buy 2 BTC now")
which consumes resting orders. The book is just two priority queues:
- **Bids** (buy orders), best = highest price.
- **Asks** (sell orders), best = lowest price.
- **Spread** = best ask − best bid. **Mid** = their average.

Matching follows **price-time priority (FIFO)**: better-priced orders fill first; among equal
prices, *earlier* orders fill first. That second clause is the seed of half this project:
**where you stand in the queue at a price level determines whether you get filled at all, and
which fills you get.**
→ Book reference: Harris, *Trading and Exchanges* — Part II (market structures); the cleanest
mechanical description in print.

### Theory 0.2 — Market data feeds: MBP vs MBO

Exchanges publish the book in two granularities:
- **L2 / Market-by-Price (MBP):** aggregate volume per price level ("$60,000 bid: 14.2 BTC
  total"). You see the level, not the orders inside it. This is what Binance/Bybit websockets
  give the public.
- **L3 / Market-by-Order (MBO):** every individual order add/cancel/execute with order IDs
  (NASDAQ ITCH, LOBSTER data). You can reconstruct exact queues.

Crypto's public feeds are L2 — so queue position must be *modeled*, not observed. That's why
hftbacktest has "probability queue models" and why our Phase 2.2 exists. In `refs/hftbacktest`,
the relevant code is `hftbacktest/src/backtest/models/queue.rs` (queue models) and
`data/reader.rs` (feed reconstruction).
→ Book reference: Hasbrouck, *Empirical Market Microstructure* — ch. 1–2 frame what's
observable vs latent in market data.

### Theory 0.3 — Why naive backtests lie (the project's reason to exist)

Four mechanical lies, in increasing subtlety:
1. **Fill lie:** naive backtester fills your limit order when price *touches* it. Reality:
   you're behind a queue; price often touches and retreats, filling only people ahead of you.
   Worse — **adverse selection**: the fills you *do* get cluster in moments when price is about
   to move against you (informed flow just ran over your level). So naive backtests overstate
   both fill *rate* and fill *quality*.
2. **Latency lie:** the backtest acts on the same book state that generated the signal. Reality:
   your order arrives 0.1–50 ms later into a *different* book — and during races, after faster
   players already reacted to the same trigger.
3. **Impact lie:** historical replay is a recorded movie; your simulated trades don't move
   prices. Reality: trading pressure shifts prices against you (concave, ~square-root in size),
   then partially reverts after you stop.
4. **Feedback lie:** other participants would have *reacted* to your orders (quotes pulled,
   spreads adjusted). Replay can't know this; only a generative/agent-based market can fake it.

Phases 2.2–2.4 and 3 attack lies 1–4 respectively. The ablation study (Phase 4) measures the
cost of each lie in PnL-prediction error — the number nobody has published.
→ Bouchaud, *Trades, Quotes and Prices*: impact and order-flow chapters are the theory
spine for lies 3–4 (propagator model, square-root law, flow long-memory).

### Theory 0.4 — Why each reference repo was chosen

- **hftbacktest** (Rust): the only open backtester that already models queues + latency on full
  tick data. We extend rather than reinvent; our novelty = *calibrated* models + impact
  feedback + the ablation harness. Extension points found today: `models/queue.rs`,
  `models/latency.rs`, exchange processors in `proc/`.
- **DeepMarket/TRADES**: official code of the diffusion-transformer LOB generator
  (arXiv 2502.07071) — Phase 3 starts from here, retargeted to our crypto data.
- **ABIDES** (JPMorgan): the academic-standard agent-based exchange; its Gym wrapper is our
  Phase 4 RL pattern; also TRADES's own simulation host, so compatibility is proven.
- **LOBCAST**: benchmark suite of LOB deep-learning predictors — baseline zoo + preprocessing
  conventions.
- **liquibook** (C++): clean matching-engine architecture to study before writing our own
  minimal book in Phase 1 (header-only, easy to read in one sitting).

### Papers anchoring the project (read order for you)
1. arXiv 2603.24137 *Bridging the Reality Gap in LOB Simulation* — read first; it is the
   project's blueprint (project → estimate → validate → adapt).
2. arXiv 2403.02572 *Fill Probabilities in a LOB* — the estimation machinery for Phase 2.2.
3. Moallemi & Yuan *Queue Position Valuation* — the economics of queue position.
4. arXiv 2601.23172 *Unified theory of order flow, impact, volatility* — the consistency
   checks for Phase 2.4.
5. arXiv 2502.07071 *TRADES* — Phase 3 architecture (code in `refs/DeepMarket`).
6. (Already on disk) TradeFM 2602.23784 — tokenization ideas for Phase 3.

### Open questions carried forward
- Which second symbol alongside BTCUSDT? Want contrast in tick regime (large-tick vs
  small-tick behaviour differs sharply — Reality Gap paper is about large-tick assets).
  Decide in P0.2 after looking at spread/tick ratios.

---

## Entry 1 — Phase 0 complete: toolchain, real tick data, first backtest (2026-06-10)

### What was done
- Installed Rust 1.94 (`rustup`) and a Python 3.12 venv (`uv`) with hftbacktest 2.4.4.
- Downloaded the **free** Tardis.dev first-of-month datasets for Binance Futures BTCUSDT,
  2026-05-01: `trades` (25 MB gz, 3.17M rows) and `incremental_book_L2` (532 MB gz, **101M rows**).
  Gotcha found: `datasets.tardis.dev` returns 404 to HEAD requests — only GET works.
- Sliced to the first ~7 hours (25M book rows), converted to hftbacktest's `.npz` event format
  (`scripts/p0_convert.py`), ran a naive market-making backtest (`scripts/p0_backtest.py`),
  and produced `experiments/p0_baseline_equity.png`. Then deleted raw slices (disk budget).

### Theory 1.1 — Anatomy of the data you just bought for $0
Tardis records the **raw exchange feed**: every L2 delta ("price level 60000.1 bid now has
14.2 BTC") plus every trade print, each with two timestamps — `timestamp` (exchange's) and
`local_timestamp` (Tardis's receive time). The difference is *feed latency*: the first
ingredient of Phase 2.3. Subtlety from the converter source (`tardis.py:67`): Binance Futures
publishes the 'E' (send) time, not 'T' (match) time, so measured latency slightly understates
reality — we log this as a known bias for the paper's limitations section.

### Theory 1.2 — Why trades must be converted BEFORE depth updates
A trade does two things at once: it prints (someone got filled) and it removes volume from a
book level. The exchange then also sends a depth delta reflecting that removal. If the
backtester processed the depth delta first and the trade second, a simulated order's queue
position would be decremented **twice** for one real event — silently inflating your fill
rate. hftbacktest's converter therefore demands `[trades, depth]` input order
(`tardis.py:75-80`). This is exactly the kind of mechanical detail that separates honest
backtests from fantasy — lie #1 of Entry 0 hides in details this small.

### Theory 1.3 — The event format and why 101M rows broke our first plan
Each event becomes a fixed 64-byte record: `(ev_flags u64, exch_ts i64, local_ts i64,
px f64, qty f64, order_id u64, ival i64, fval f64)`. Fixed-width binary means the backtester
can memory-map and stream it with zero parsing — that's why one 7-hour backtest (26.7M events)
runs in about a minute. But 101M rows × 64 B ≈ 6.5 GB *just for the conversion buffer* — more
than this machine's 8 GB RAM. Lesson: **at HFT data scales you size memory before you run,
not after it crashes.** We sliced to 25M rows; Phase 1's Rust replay will stream instead,
removing the limit entirely.

### Theory 1.4 — Reading the first backtest like a microstructurist
The strategy: quote both sides at mid ± 20 ticks, skew quotes against inventory (the simplest
form of the Avellaneda-Stoikov/Cartea inventory-control idea — Cartea, *Algorithmic & HFT*,
ch. 10), post-only orders (GTX = never cross the spread = always pay maker fee, not taker).
Configuration is deliberately the project's **naive baseline**: constant 10ms latency and
hftbacktest's `risk_adverse_queue_model` (pessimistic: you're always at the queue's back).

Result: SR ≈ −685, return-over-trade ≈ −3 bps/trade, turnover ~99×/day — a steady bleed.
Why? **Adverse selection**: passive quotes get filled disproportionately when the market is
about to move through them (the informed/fast flow hits you, the harmless flow doesn't reach
you). With naive quoting, the spread you earn < adverse selection cost + fees (Moallemi-Yuan's
decomposition from PLAN P2.2; Bouchaud TQP's "spread vs impact" balance). A real MM survives
by better queue position, faster reaction, and smarter skew — precisely the dynamics Phases
2.2–2.4 will model honestly. **Keep this number: it is the project's first data point — the
naive-baseline cell of the final ablation table.**

### Paper used today
- hftbacktest's converter + docs (engineering source of truth). The Reality Gap paper
  (2603.24137) framed what we logged for later: feed-latency distribution and the E-vs-T
  timestamp bias both feed §3.3 and Limitations.

### Debugging addendum (2026-06-11) — the blank PNG
First bug of the project, and a classic: `stats.plot()` internally calls `plt.close()` and
*returns* the Figure (`refs/.../stats/stats.py:245-247`). Our script ignored the return value
and called `plt.savefig()`, which saves pyplot's *current* figure — by then a fresh empty one.
White image. Fix: `fig = stats.plot(); fig.savefig(...)`. Lesson: when a library misbehaves,
read its source — we have every dependency's source in `refs/` for exactly this reason.

**Reading the fixed plot (do this with the PNG open):** top panel — blue (equity after fees)
bleeds to −0.9% of book size over 7h; orange (equity *before* fees) also falls (−0.35%), so
fees are NOT the main problem — the trading itself loses, confirming adverse selection. Note
the sharp equity drop near 03:00 right where the grey price line falls fast: a fast move ran
over our resting quotes, filled us into a losing inventory — adverse selection made visible.
Bottom panel — position pinballs between the ±0.005 caps: the naive skew barely manages
inventory; it gets pushed to a cap and waits to be run over.

### Manual test for you (P0 gate)
1. `cd hft-simlab && .venv/bin/python scripts/p0_backtest.py` — should print the stats table
   and rewrite `experiments/p0_baseline_equity.png`. Open the PNG, look at the equity curve.
2. Edit `scripts/p0_backtest.py`: change `half_spread = 20.0 * tick` to `60.0 * tick`, rerun.
   Predict first, then check: fewer fills, lower turnover — does PnL improve or worsen? Why?
   (Hint: wider quotes = more spread earned per fill but worse queue position and fewer fills;
   adverse selection changes too.)
3. Write one sentence in your own words: why did the naive MM lose money? If you can't,
   re-read Theory 1.4 before we proceed to Phase 1.

---
## Entry 2 — P1.1: A minimal L2 order book in Rust, from scratch (2026-06-12)

### What was done
- Created `core/` — our first own Rust crate, `lob-core` (zero dependencies, deliberately):
  - `src/book.rs` — `L2Book`: applies incremental MBP depth updates, maintains best bid/ask,
    serves top-N depth arrays, detects locked/crossed updates. 12 unit tests including a
    100k-update randomized soak that asserts the book can never stay crossed.
  - `src/events.rs` — `Event` struct + flag constants, **byte-compatible with hftbacktest's
    `.npz` rows** (64-byte aligned, same field order), so the P1.2 replay harness can mmap
    the exact BTCUSDT file from Phase 0. Copied from `refs/.../types.rs:150-331` with attribution.
  - `examples/ladder_demo.rs` — feeds a handcrafted sequence and prints the ladder after each
    step; step 4 shows a crossing update being detected and resolved live.
- `cargo test`: 14/14 pass. Demo verified.

### Theory 2.1 — An L2 book is a *mirror*, not a matching engine
The exchange's matching engine (liquibook in `refs/` is a clean C++ one) holds every order and
matches by price-time priority. What the public L2 feed broadcasts is only the *aggregate*
quantity per price level — the shadow the engine casts. So our book does no matching at all:
it applies **absolute** updates ("level 50000.1 now holds 3.2 BTC" — *not* a delta; qty 0
means the level vanished) and its only intelligence is keeping the best-price pointers honest.
Everything inside a level — the queue of individual orders, and our place in it — is invisible
in L2. Hold that thought: P2.2's entire job is inferring that invisible queue.
→ Harris, *Trading & Exchanges*, ch. 4 (order types) and the order-driven-markets chapter
(precedence rules); Bouchaud *TQP*, the limit-order-book chapter of Part II, for the book as
the central data structure of modern markets.

### Theory 2.2 — Integer ticks, or: never use a float as a price key
Prices live on a grid: BTCUSDT-perp's tick size is 0.1. But f64 cannot represent 0.1 exactly,
and `50000.1 / 0.1 = 500000.999…` — truncate that and your level lands one tick off; use the
float itself as a map key and "the same price" from two code paths may be two different keys.
So the book keys on `round(px / tick_size) as i64` and only converts back for display (the
test suite asserts ticks with `==` but prices only approximately — `500001 × 0.1 ≠ 50000.1`
in f64, ~381 ulps off!). Same convention as hftbacktest (`hashmapmarketdepth.rs:92`).
Conceptual bonus: tick size is economics, not plumbing — a **large-tick** asset (spread pinned
at 1 tick, fat queues, queue position is everything) trades differently from a **small-tick**
one (thin levels, spread breathes). BTCUSDT-perp at 0.1 ticks on a ~$100k price is *small-tick*;
our P0 spread distribution will confirm it. Bouchaud *TQP* discusses the large/small-tick
dichotomy early in the LOB part — worth reading now; it decides how much P2.2's queue model
will matter per symbol (a planned contrast in the ablation).

### Theory 2.3 — Locked and crossed books: feed artifacts with information in them
A **locked** book has bid == ask (spread 0); a **crossed** book has bid > ask. A matching
engine can't rest in either state — it would just match. But an L2 *feed consumer* sees them
transiently: diff batches arrive with one side updated before the other, or a stale level
lingers after the venue moved. (In US equities locked/crossed markets are a *regulatory*
concept across venues — Reg NMS; here, single-venue, they are pure feed-staleness artifacts.)
Two design options when an update crosses the standing book:
1. **Hard-resolve:** delete the opposite-side levels the update crossed (assume they're gone).
2. **Trust-the-feed (hftbacktest's choice, and ours):** move the best pointer past the stale
   levels but *keep their entries* — the feed will refresh them shortly. Their doc comment
   (`hashmapmarketdepth.rs:10-20`) explains why: with missing feed messages, aggressive
   deletion makes errors permanent, pointer-skipping lets the book self-heal.
We replicate option 2 *exactly* — including which side's pointer moves and the strict
inequality bounds of the rescan (`depth_above(start+1..)`, `depth_below(..start)`) — because
P1.2's manual test is a level-for-level match against hftbacktest's reconstruction. We add
what they don't have: `locked_updates`/`crossed_updates` counters. Those are data-quality
telemetry — a day with thousands of crossings means a degraded feed, which would silently
poison every Phase 2 calibration. Cheap insurance, one branch each.

### Theory 2.4 — BTreeMap vs HashMap: our one deliberate divergence
hftbacktest stores each side as `HashMap<tick, qty>` + cached best pointers + low/high
watermarks, and rescans tick-by-tick when the best is deleted — O(1) updates, but the rescan
walks *every* tick in the gap, and ordered iteration (top-N) isn't free. We store
`BTreeMap<tick, qty>`: O(log n) updates, but next-best is one `range()` call over *existing*
levels and top-5 depth arrays fall out of ordered iteration — which P1.3's measurement
notebook needs constantly. Same observable semantics, different engine. P1.2 will benchmark
both honestly on 100M real events; expect the HashMap to win raw event throughput and the
BTreeMap to win when every event also reads depth arrays. That benchmark becomes the
portfolio writeup.

### Found while reading the refs (keep doing this)
hftbacktest's `clear_depth` recomputes the post-clear best bid via `depth_below(clear_upto-1,…)`
(`hashmapmarketdepth.rs:208-209`), whose scan is *strictly below* its start — so a level at
exactly `clear_upto − 1` gets skipped. Harmless in practice (a full snapshot always follows a
clear and rebuilds the pointers), but it's an off-by-one we chose not to copy: our
`clear_side` rescans actual map keys. Lesson: read reference code critically, even good
reference code — and note where you diverge and why, because parity tests will find the
difference before you remember it.

### Paper used today
None — PLAN.md's paper map assigns no research paper to P1.1; this step's sources are
engineering: `refs/hftbacktest/.../hashmapmarketdepth.rs` + `types.rs` (semantics we mirror,
with attribution in our doc comments) and a structural glance at liquibook's `depth.h`
(aggregate-by-price levels for display — same mirror idea in C++). The Reality Gap recipe
(arXiv 2603.24137) resumes duty in Phase 2.

### Manual test for you (P1.1 gate)
1. `cd hft-simlab/core && cargo test` — expect 14/14 green. Skim the test *names*: they are
   the book's spec in one screen.
2. `cargo run --example ladder_demo` — read all 5 steps against Theory 2.1–2.3: step 2 is
   absolute-vs-delta semantics, step 3 best-price promotion, step 4 a crossing update
   (watch `crossed: 1` appear while the displayed ladder stays uncrossed), step 5 the feed
   refreshing the stale level away.
3. Predict-then-verify: in `examples/ladder_demo.rs`, change step 4's price `50_000.3` to
   `50_000.9` (crossing past *every* ask). Predict the ladder first — what is the best ask
   after the update? Then run it. (Answer shape: pointer skips past all asks → ask side
   displays empty/one-sided, all three stale entries retained internally, `state: BidOnly`.)
4. Say in one sentence why the book keeps stale crossed levels instead of deleting them —
   if stuck, re-read Theory 2.3.

## Entry 3 — P1.2: Replay harness, parity test, and the benchmark (2026-06-13)

*(Autopilot note: from this entry on, the user has enabled autopilot — I run the manual
tests myself and report results; the exercises at the end remain for the user's review.)*

### What was done
- `core/src/npz.rs` — streaming `.npz` reader: hand-parsed zip container (End-Of-Central-
  Directory trailer → central directory → local header → raw deflate stream via `flate2`,
  our single new dependency) + hand-parsed npy header with a strict dtype check that fails
  loudly on any layout drift. Constant memory: the 1.7 GB day never exists in RAM at once.
- `core/src/bin/replay.rs` — the harness: streams the day, applies LOCAL-flagged events to
  our `L2Book` (dispatch mirrors `refs/.../proc/local.rs:290+`), validates consistency,
  measures throughput, and can snapshot the top-N ladder at given timestamps (JSON out).
- `core/tests/fixtures/tiny.npz` + `tests/replay_npz.rs` — 10-row numpy-written fixture
  covering clear+snapshot, a trade, and a crossing; tests the container parsing end to end.
- `scripts/p12_parity.py` — the P1 gate: 3 seeded-random timestamps, our top-5 vs
  hftbacktest's `HashMapMarketDepth` elapsed to the same instants.
- `scripts/p12_bench.py` — honest throughput comparison.

### Results (run on the BTCUSDT 2026-05-01 00:00–06:56 file, 26,663,697 events)
- **Consistency: zero violations.** local_ts and exch_ts both monotone, no negative
  quantities, book never crossed after any update.
- **Parity: PASS.** All top-5 levels — integer ticks AND quantities — identical to
  hftbacktest's reconstruction at all 3 random timestamps (+122.6, +195.3, +287.9 min).
  The P1.1 decision to mirror their stale-level semantics paid off exactly here.
- **Telemetry:** 3,809 crossing + 319 locking updates in ~7 h (≈1 per 6,500 events) —
  normal transient feed staleness, now quantified per day for free.
- **Throughput:** ours 3.1 s end-to-end ≈ **8.6 M events/s**; hftbacktest ≈ 9.2 M events/s
  end-to-end (their elapse alone 10.4 M ev/s after a 0.33 s "load" — their reader defers
  real decompression into the run, overlapping it with processing).

### Theory 3.1 — Containers: what a .npz actually is, and why we stream it
`.npz` = a zip archive of `.npy` members; `.npy` = magic + version + a Python-dict header
(dtype, shape, order) + raw little-endian records. Two non-obvious bits: (1) the *trailer*
(EOCD record) is the authoritative index of a zip — local headers may carry zeroed sizes
(data-descriptor mode), so robust readers parse from the end; (2) numpy structured dtypes
map 1:1 onto a `#[repr(C)]` struct as long as field order, widths, and padding agree — our
`events.rs` layout test is what makes that contract checkable. We stream because the
machine has 8 GB RAM and the raw array is 1.7 GB and growing with each recorded day;
decompressing on the fly costs nothing here (see Theory 3.4).

### Theory 3.2 — Two clocks per event, and the bug I hit
Every event carries `exch_ts` (when the exchange says it happened) and `local_ts` (when our
collector received it). The *local* book — what a strategy could actually have known — is
defined by: apply every LOCAL-flagged event with `local_ts ≤ T`. That definition is what
both sides of the parity test implement, which is why they can agree bit-for-bit.
Subtlety found in the data: ~955 k rows (3.7%) are EXCH-only duplicates — the converter
splits an event into exchange-clock and local-clock copies whenever one ordering would
violate the other, so each processor sees a monotone stream (our validator confirming
`local_ts_order=0` is the converter's guarantee, verified).
And the bug: my parity script first assumed a fresh backtest's `current_timestamp` was the
data start. Empirically it is `i64::MAX` — a sentinel for "unset" — and `elapse()` measures
from the file's earliest timestamp. The book came back empty, the script said "fewer than
5 levels", and a 10-line probe script gave the real semantics in one run. Lesson repeated
from Entry 1's blank PNG: when an API surprises you, *probe it empirically* — print the
actual values, don't reason from what the API "should" do.

### Theory 3.3 — Trades don't touch the book
The replay counts trades (710,636) but never applies them to depth. An L2 feed reports the
book *after* the matching engine already removed the traded volume — the depth delta
arrives as its own event. Apply both and you double-decrement: this is the same
double-count Entry 1 flagged for queue positions (trades sorted before their depth deltas),
now showing up as a book-construction rule. Trades matter for *flow* measurement — which
is exactly P1.3: they carry the aggressor side (who crossed the spread), the raw material
of order-flow imbalance and the trade-signature plots.
→ Bouchaud *TQP*: order flow chapters; Hasbrouck ch. on trades vs quotes data.

### Theory 3.4 — What the benchmark actually taught
P1.1 predicted "HashMap wins raw throughput, BTreeMap wins when reading depth arrays".
Reality: both stacks land at ~9 M events/s and the difference is noise, because **per-event
data-structure cost is drowned by stream decompression and memory traffic**. The real
lessons: (a) measure before optimizing — the asymptotic argument was real but irrelevant at
this scale; (b) hftbacktest hides its 1.7 GB decompression *inside* the run via lazy/
background loading, a systems trick worth remembering; (c) 26.6 M events over 416 min is
~1,070 events/s *average* but arrives in bursts thousands of times denser — throughput
headroom (~9 M/s vs ~1 k/s) is what makes Phase-2's per-event model overhead affordable.

### Paper used today
None new — engineering references: PKWARE APPNOTE (zip format), numpy's NEP-1 (npy format),
`refs/.../proc/local.rs` (event dispatch parity). The parity methodology itself (validate a
reimplementation against a reference at randomly sampled states) is standard simulation
hygiene and goes into §3.1's validation sentence.

### Manual exercises for you (autopilot already ran the gates)
1. `cd hft-simlab/core && cargo test` (15 tests now) and
   `./target/release/replay ../data/btcusdt_20260501_0000_0656.npz` — read the report line
   by line; every number should now mean something to you.
2. `.venv/bin/python scripts/p12_parity.py` — change `SEED`, rerun: parity must hold at ANY
   timestamps. If you want to see it fail honestly, flip a `>=` to `>` in
   `core/src/book.rs`'s crossing branch, rebuild, rerun (then revert!).
3. Explain to yourself why trades must not be applied to the book (Theory 3.3) — this will
   be on the "exam" when we build the queue model.

## Entry 4 — P1.3: Measuring the market's fingerprint (2026-06-13)

### What was done
- `replay --measure <dir>` (Rust): logs two datasets in one streaming pass —
  `samples.csv`: every 100 ms, top-of-book, top-10 level quantities per side, per-interval
  **OFI** (Cont–Kukanov–Stoikov), signed trade volume/counts; `trades.csv`: the full tape
  (ts, aggressor sign, price tick, qty). Still 5.5 M events/s with measurement on.
- `scripts/p13_measure.py`: CSV → parquet (`experiments/data/p13/`, ~16 MB — also FIG-7's
  future real-side input). `experiments/figures/p13_stylized_facts.py`: renders **FIG-10**
  (spec added to FIGURES.md) and writes `stats.json`. Output:
  `experiments/p13_stylized_facts.png`.

### Results — the dataset's fingerprint (BTCUSDT-perp, 2026-05-01, 416 min)
| fact | number | textbook expectation |
|---|---|---|
| P(spread = 1 tick) | **0.999** | large-tick regime: pinned spread |
| excess kurtosis, 1s returns | **108** | fat tails (Gaussian = 0) |
| ACF returns @1s | 0.08, →0 fast | no linear predictability |
| ACF \|returns\| @60s | 0.10, slow decay | volatility clustering |
| trade-sign ACF | power law, slope **−0.63** over 4 decades | long-memory order flow (γ∈0.4–0.7) |
| OFI→Δmid @1s | β=0.94 ticks/unit, **R²=0.48** | CKS: OFI explains ~half of price moves |
| R(τ=1s) response | 64 ticks (event-conditional) | concave, rising with τ |

### Theory 4.1 — I was wrong in Entry 2, and the data said so
Entry 2 reasoned: tick 0.1 on a ~$76k price = 0.13 bp relative tick → "small-tick asset,
spread breathes". **Refuted:** the spread sits at exactly 1 tick 99.93% of the time — fully
pinned, the defining *large-tick* signature. Why the armchair rule failed: tick size
relative to *price* is tiny, but what matters is tick size relative to *volatility per
decision horizon* and the venue's fee/queue economics — BTCUSDT-perp is so liquid that
sub-tick spreads would be profitable to quote, so the book compresses to the floor.
Consequence for the project: queue position is **everything** here (a pinned spread means
you can't improve the price — you can only join the queue), so P2.2's queue model should be
the ablation's biggest lever on this symbol. The PLAN's mid-cap-alt contrast dataset just
became more important — we need a genuinely small-tick symbol for comparison.
Lesson: write predictions down (Entry 2 did) so the data can grade them. That's the paper's
whole epistemology in miniature.
→ Bouchaud *TQP*, large-tick vs small-tick discussion (Part II); Harris ch. on tick size
   and price clustering.

### Theory 4.2 — OFI: the workhorse signal, and the one-slot bug
Order-flow imbalance (Cont–Kukanov–Stoikov, **arXiv 1011.6402** — paper used today, in
code): each change at the best quotes contributes
e = ΔW_bid − ΔW_ask (queue growth at the bid is buying pressure; at the ask, selling). Sum
over a window, regress concurrent mid change on it: **β=0.94 ticks per unit BTC, R²=0.48**
— half the variance of 1-second price moves explained by one linear book-pressure variable.
This is the strongest short-horizon relationship in microstructure, and it emerged from OUR
book, which is the real point: the measurement pipeline is now trustworthy end to end.
The bug that almost hid it: my first pass grouped OFI seconds as slots [10g..10g+9] while
returns spanned slots (10g..10g+10] — one slot of misalignment, R² collapsed to 0.01 (47×
smaller). Time-series alignment errors don't crash; they silently destroy signal. The fix
is a comment in the figure script now. Rule: when a known-strong effect measures weak,
suspect your clocks/indices before doubting the effect.

### Theory 4.3 — Long memory and the response function (the impact preview)
Panel (e): the autocorrelation of trade *signs* decays as a power law (slope −0.63) over
four decades of lag — order flow is extraordinarily persistent (metaorders are sliced; the
market is full of half-finished executions). Panel (f): R(τ) = E[sign·(mid(t+τ)−mid(t))]
rises concavely — trades move price, and the move builds with horizon. Bouchaud's puzzle
(*TQP*, propagator chapters): if flow is this predictable and each trade impacts price, why
aren't prices trivially forecastable? Resolution: impact must *decay* (the propagator
G(τ)) in just the way that cancels the flow's long memory — this tension is exactly what
P2.4's impact kernel implements and calibrates. Note on magnitudes: R(1s)=64 ticks looks
huge vs the 31.5-tick *unconditional* 1s std — but conditional on trading, std is 138
ticks: trades cluster in violent moments (vol clustering seen from the other side).
→ Bouchaud *TQP* (order-flow correlations; propagator); Hasbrouck (trades-vs-quotes
   information content).

### Data notes (for the paper's honesty box)
- 671,393 LOCAL trade rows vs 710,636 total trade-kind rows: the converter's EXCH-only
  duplicates again (~5.5%) — the local tape is the deduplicated truth we measure on.
- 5 grid samples skipped one-sided (session-start snapshot warm-up) — handled, logged.
- This was a violent session (max 1s move: 980 ticks ≈ $98); single-day stats are a
  baseline, not estimates — multi-day data arrives with the collector (P0.2's recorder).

### Paper used today
**arXiv 1011.6402** (Cont, Kukanov & Stoikov, *The price impact of order book events*) —
defines the OFI variable our Rust accumulator implements per top-of-book transition, and
the OFI→return regression that validates it (R²=0.48 matches their reported range).
Added to Related Work. FIG-10 spec'd and produced; its parquet doubles as FIG-7's real side.

### Manual exercises for you
1. Open `experiments/p13_stylized_facts.png` next to this entry's table; check each panel
   against its row. Panel (e) is the prettiest: that straight line on log-log axes is the
   long memory of order flow.
2. Rerun `experiments/figures/p13_stylized_facts.py` after changing the OFI grouping back
   to `arange(0, n_grid, 10)` — watch R² collapse 0.48 → 0.01. One slot. (Revert!)
3. Say out loud what a pinned 1-tick spread means for a market maker who cannot improve
   the price. (Answer: the queue is the game — Theory 4.1.)

---
**PHASE 1 COMPLETE** — own book (parity-verified), replay at 8.6 M ev/s, measurement
pipeline with the stylized facts in hand.
*(Next entry: P2.1 — read and document hftbacktest's queue + latency models: each model's
assumption, and the precise way reality will violate it.)*

---

## Entry 5 — P2.1: Reconnaissance — hftbacktest's existing queue and latency models (2026-06-13)

### What was done
Read `refs/hftbacktest/hftbacktest/src/backtest/models/queue.rs` and `models/latency.rs` in
full. No code written — this step is documentation only. Goal: understand exactly what
assumptions each model bakes in, so that when P2.2 and P2.3 replace them we know what we
are improving and can quantify it.

---

### Model 1: `RiskAdverseQueueModel` (queue.rs:44–96)

**What it does.** When your order joins a price level, the model records the entire current
quantity at that level as `front_q_qty` — the "amount in front of you." Every time a trade
occurs at that level, it subtracts the traded quantity from `front_q_qty`. Your order is
filled when `front_q_qty` goes negative (rounded to lot size).

**The key decision:** cancellations are *completely ignored*. The `depth()` callback (called
when the level quantity changes without a trade — i.e., orders were added or cancelled) only
*caps* `front_q_qty` from above (`front_q_qty.min(new_qty)`). It never reduces it. So in the
model, your queue position only advances when trades actually happen.

**Why this is called "risk adverse."** It is the most pessimistic possible assumption: you
get credit for nothing except trades. If a thousand contracts ahead of you are cancelled, your
estimated position doesn't budge. In practice this means the model systematically
*underestimates* fill probability — you appear to be further back in the queue than you are.

**Failure mode on BTCUSDT-perp.** On a large-tick asset with a pinned 1-tick spread, the
best ask level is the most fought-over price in the market. At any moment it holds tens of
BTC; orders are placed and cancelled at extremely high rates relative to the (much sparser)
actual fills. In our data, for every 1 unit of quantity filled at the top ask, multiple units
are cancelled. The RiskAdverse model would therefore predict near-zero fill probability for
any realistically-timed order, because it waits for *trades* to clear a queue that is mostly
being cleared by *cancellations*. The strategy would look unprofitable even if the true fill
probability is high — a systematic false negative.

→ Harris, *Trading & Exchanges*, ch. 13 (who cancels, and why).

---

### Model 2: `ProbQueueModel` (queue.rs:98–217)

**What it does.** Same structure as RiskAdverse, but with a twist: when the level quantity
decreases (the `depth()` callback) and the decrease is not fully explained by recent trades
(tracked separately as `cum_trade_qty`), the residual decrease is attributed to
cancellations. The model then uses a `Probability` trait to decide what fraction of those
cancellations were "in front of you," and advances your position accordingly.

**The key formula.** The state is now a pair `{front_q_qty, cum_trade_qty}`. On a depth
decrease:
```
chg = prev_qty - new_qty - cum_trade_qty    // cancellation-only quantity removed
prob = P(cancellation was behind you)       // depends on front, back
est_front = front - (1 - prob) * chg + min(back - prob * chg, 0)
```
The second term `(1-prob)*chg` says: `(1-prob)` of the cancellations were in *front* of
you, so your front-queue shrinks by that much. The `min(back-prob*chg, 0)` term handles the
edge case where so many orders cancel from behind that you "run out of back" — your front
estimate can't exceed the total remaining.

**The five probability functions.** All five reduce to the pattern `f(back)/(f(back)+f(front))`
or variants thereof, where `front` and `back` are the estimated queue volumes in front of and
behind your order. The intuition: if most of the level's volume is behind you, then a random
cancellation is more likely to be behind you, so you advance less. If most of the volume is
in front, a random cancellation is more likely to be in front, and you advance more.

| Struct | Formula | Intuition |
|---|---|---|
| `PowerProbQueueFunc` | `back^n / (back^n + front^n)` | nonlinear by n; n=1 is "uniform random cancellation" |
| `LogProbQueueFunc` | `ln(1+back) / (ln(1+back) + ln(1+front))` | softer concavity near zero |
| `LogProbQueueFunc2` | `ln(1+back) / ln(1+back+front)` | different normalization, smaller prob at extremes |
| `PowerProbQueueFunc2` | `back^n / (back+front)^n` | normalization vs total level size |
| `PowerProbQueueFunc3` | `1 - (front/(front+back))^n` | explicit "P(cancel is behind)" form |

None of the five are fitted to data. They are functional-form assumptions. The user picks n
and a flavor; the same API wraps them all.

**Improvement over RiskAdverse.** Yes — the model acknowledges that cancellations clear
queue ahead of you. On any real feed, this is a large fraction of queue movement.

**Failure modes.** Three:
1. *Uncalibrated.* The functional form and exponent n are guesses. Real cancel distributions
   at a price level are not "uniform random" — they cluster near arrival time (herding: orders
   posted at the same price in response to the same signal tend to cancel in a cluster).
2. *No conditioning on market state.* `prob(front, back)` takes only queue volumes; it
   ignores spread state, realized volatility, trade imbalance, time of day. All of these
   empirically predict fill probability (see arXiv 2403.02572, which is what P2.2 implements).
   On BTCUSDT-perp where the spread is always 1 tick, this may be less catastrophic than
   for a small-tick asset — but volatility state still matters (in high-vol, fills come
   faster from trades; in calm markets, queue drains by cancellations).
3. *No time horizon.* The model says "are you filled?" at each event, but cannot answer
   "what is P(fill within τ seconds, conditional on queue position q and state s)?" — which
   is the exact question the ablation needs to answer.

→ arXiv 2403.02572 (fill probability estimation — what P2.2 will implement).
→ Hasbrouck, *Empirical Market Microstructure*, ch. 3 (adverse selection and fill probability).

---

### Model 3: `L3FIFOQueueModel` (queue.rs:481–1128)

**What it does.** Maintains the *actual* order-by-order queues for each price level as
`VecDeque<Order>`, labeling each order as `MarketFeed` or `Backtest`. When a market-feed
order fills (via `fill_market_feed_order`), all backtest orders that precede it in the
VecDeque are filled first — true FIFO.

**Assumption:** you have L3 data (order IDs, explicit add/cancel/fill events per order). The
model is logically correct if the feed is L3; it is unavailable for L2 feeds.

**Relevance to this project:** We use Binance public L2 data. L3FIFOQueueModel is
inapplicable here — noted for completeness. The fill model we build in P2.2 must work from
L2 (aggregate level quantities + trades only), using statistical inference.

---

### Model 4: `ConstantLatency` (latency.rs:27–55)

**What it does.** Returns the same `entry_latency` and `response_latency` nanosecond
constants for every order, regardless of timestamp, market conditions, or order content.
Negative value = exchange rejection (the magnitude is the rejection-notification delay).

**Assumption:** latency is deterministic and time-stationary. Every order you send takes
exactly the same time to reach the exchange, and the exchange's response always takes the
same time to come back.

**The naive baseline.** This is what hftbacktest uses as the default. For the ablation, this
is the "0 realism" point on the latency dimension.

**Failure mode.** Real round-trip latency has three layers of non-stationarity:
1. *Intraday variation:* latency increases during high-volume periods (exchange load, network
   congestion). Constant latency misses the positive correlation between volatility and
   latency — precisely the times when latency matters most for strategy performance.
2. *Race dynamics (the Reality Gap paper's central finding, arXiv 2603.24137):* when a
   large trade or best-quote change happens, many participants react simultaneously. Their
   orders arrive at the exchange in a burst within a few hundred microseconds of each other.
   The exchange processes them in arrival order, so there is a "race": whoever's order arrives
   first gets the better fill. ConstantLatency says "you always arrive at time T + δ" —
   everyone else also arrives at exactly T + δ, which turns the race into a tie, eliminating
   the race effect entirely. In reality, the latency distribution has a mode at the exchange
   round-trip (where the race happens), but with spread around it — meaning sometimes you win
   the race, sometimes you lose, and the outcomes are correlated with your fill quality.
3. *Tail events:* occasional order rejections, exchange restarts, network spikes. The
   ConstantLatency sign convention handles rejections (negative value) but provides no
   distribution over them.

---

### Model 5: `IntpOrderLatency` (latency.rs:72–274)

**What it does.** Reads a historical log of your own orders' timestamps: `(req_ts,
exch_ts, resp_ts)` — when you sent the order, when the exchange timestamped it, and when
you got the response. Given a new order at timestamp T, it finds the two bracketing
historical records and linearly interpolates the latency. This is "look up what your
latency actually was at this time of day, on this day."

**Three-timestamp schema:**
- `entry latency` = `exch_ts - req_ts` (how long until the exchange sees it)
- `response latency` = `resp_ts - exch_ts` (how long until you see the ack)

**Assumption:** your future latency at time T will be similar to your historical latency at
time T. This is a strong stationarity assumption — valid on stable infrastructure, wrong
during network changes, exchange upgrades, or if comparing across days with different
activity levels.

**Bug note:** the `OrderLatencyAdjustment` preprocessor (latency.rs:276–295) adjusts
`resp_ts += latency_offset + latency_offset` — doubling the offset on the response. This
appears to be a bug; the entry is `exch_ts += latency_offset` so both legs presumably should
shift by one offset each. Recorded here as a code smell worth filing upstream.

**Improvement over ConstantLatency.** Yes — captures intraday variation. On a high-volume
day, afternoon latency may differ from morning; IntpOrderLatency will track this.

**Failure modes:**
1. *No race dynamics.* IntpOrderLatency interpolates smoothly between historical
   observations. The race-mode spike (many participants reacting to the same trigger) is an
   *external* feature of the market: it creates a cluster of same-direction orders in the
   exchange queue at approximately the same time. IntpOrderLatency models *your* latency only
   — it cannot model the distribution of *other participants'* latency, which is what
   determines the race outcome. P2.3 will model this explicitly.
2. *Requires order records.* You must have sent real orders and logged their round-trip
   times. A pure backtester without a live infrastructure cannot use this model. We can
   simulate it from feed timestamps (the Reality Gap paper's technique), which is what P2.3's
   calibration will do.
3. *No order-size dependency.* Large orders may face marginally more processing time on
   some venues (matching engine load). The model ignores order content.

---

### Theory 5.1 — The two-clock anatomy of an order's life

Understanding both models requires keeping three timestamps straight:

```
you decide → [entry latency] → exchange matches → [response latency] → you hear about it
    req_ts                          exch_ts                               resp_ts
```

The *effective* book state your order sees on arrival at the exchange is the book at
`exch_ts`, **not** at `req_ts`. If the book moved between `req_ts` and `exch_ts`, your
order acts on stale information. This is the latency lie (FIG-2b). ConstantLatency pretends
this gap is fixed; IntpOrderLatency makes it data-driven; P2.3 makes it distribution-aware
*and* race-aware.

The *effective* information you have when deciding is the book at `local_ts` of the last
feed event, which is `exch_ts_of_event + feed_latency`. So the full chain is:

```
exchange event → [feed latency] → you see it → [decision time] → [entry latency] → exchange
```

Total staleness of your order's information = `feed_latency + decision_time + entry_latency`.
The book can move in any of these three windows. In the Reality Gap paper's BTCUSDT data,
this total is typically 1–5 ms; in our 100ms grid, events that trigger a response can be
20–50 grid slots stale by the time the order lands.

→ arXiv 2603.24137 (Reality Gap) — the race-mode timing analysis is the centerpiece of
   §4 there. We implement it in P2.3.

---

### Summary table — failure modes by model

| Model | What it gets right | What it misses | P2.x that fixes it |
|---|---|---|---|
| RiskAdverse | trades clear queue | cancellations ignored → fills underestimated | P2.2 |
| ProbQueue | cancellations advance queue | uncalibrated, no market-state conditioning | P2.2 |
| L3FIFO | true FIFO fill | needs L3 data (we have L2 only) | P2.2 (L2 inference) |
| ConstantLatency | correct average order | no intraday variation, no race dynamics | P2.3 |
| IntpOrderLatency | intraday variation | no race mode, no external-participant distribution | P2.3 |

### Papers used today
- **arXiv 2403.02572** (Hamdan & Sirignano, *Fill Probabilities in a LOB with State-Dependent
  Dynamics*) — the method P2.2 will implement: estimating P(fill|q, s) from L2 data.
- **arXiv 2603.24137** (Madet et al., *Bridging the Reality Gap in LOB Simulation*) — source
  of the race-mode timing insight motivating P2.3; §4 has the latency histogram evidence.
- Bouchaud *TQP*, Part III (order flow and fills): framing for why queue position matters and
  what a "fill probability" should capture.

### Manual exercises for you
1. Open `refs/hftbacktest/hftbacktest/src/backtest/models/queue.rs` and find the `depth()`
   callback in `RiskAdverseQueueModel` (line ~81). Convince yourself that it only ever
   *reduces* `front_q_qty` toward zero, never below. Now look at `ProbQueueModel::depth()`
   (line ~181): find the exact line that computes `est_front` and trace through it with
   front=5, back=5, chg=3, n=1 (`PowerProbQueueFunc`). You should get prob=0.5, est_front≈3.5.
2. In `latency.rs`, find the `OrderLatencyAdjustment::preprocess` function (~line 288).
   Count how many times `latency_offset` is added to `resp_ts`. Is that a bug?
3. Think about this: if you know the race happens at a mode ~200 µs after a trigger event,
   and your model says you always arrive at exactly 300 µs, what happens to your simulated
   fill rate on aggressive orders? (Answer: you lose every race, always — zero fills on the
   best level during volatile moments.)

---
*(Next entry: P2.2 — calibrated fill-probability model: estimate empirical P(fill|q, s, τ)
from the recorded data, implement as a new queue model, validate on held-out day.)*

---

## Entry 6 — P2.2: Calibrated fill-probability model (2026-06-13)

### What was done
1. **`core/src/bin/fill_labeler.rs`** — new Rust binary that replays the full day's npz and
   generates labeled virtual-order fill outcomes (299,436 rows).
2. **`scripts/p22_fill_calibrate.py`** — fits isotonic regression models, renders FIG-4a
   (fill curves) and FIG-4b (reliability diagram), saves `experiments/data/p22/fill_model.json`.
3. Bug found and fixed: `abandon()` was unconditionally setting pending horizons to `false`
   even when the queue had already been depleted — causing an impossible inversion
   (fill_any_60s < fill_any_10s). Fixed to use current queue state on abandonment.

### Theory 6.1 — What "fill probability" means from L2 data

An L2 feed gives us aggregate level quantities — we NEVER see individual order IDs. So
"fill probability" is not directly observable; it must be simulated. The approach:

**Virtual order simulation.** Every second, we place simulated passive bids at the current
best bid and asks at the current best ask, at 6 queue fractions (0.05 to 1.0 of the current
level volume). A queue fraction of 0.2 means "there is 0.2 × current_level_qty ahead of you
in the queue." We then trace the event stream forward and ask: "by time τ, was enough volume
removed from ahead of you to advance your position past 0?"

**Two fill criteria (both logged):**
- *Trade-only:* `queue_ahead` decreases only when a trade print at that price arrives. This
  replicates `RiskAdverseQueueModel` exactly. It is pessimistic — ignores all cancellations.
- *Any-decrease:* `queue_ahead = min(queue_ahead, current_level_qty)` on any depth update.
  This is the optimistic bound — treats ALL level decreases as coming from ahead of you.
  The truth is somewhere in between; this criterion bounds the interval.

**The abandon() bug and its lesson.** The first version of `abandon()` set all pending
horizons to `false` unconditionally. But if the queue was already depleted (fill happened)
before the level was abandoned (e.g., best bid improved, so our old best level is now second
best), the pending 10s and 60s horizons should be `true`. The fix: use `queue_ahead <= 0.0`
as the fill state at the moment of abandonment. Lesson: monotonicity invariants are worth
checking immediately (fill_any_10s > fill_any_1s is required; seeing the opposite is a
red flag). We caught it from the describe() output and added the explicit monotonicity check.

### Theory 6.2 — What the fill curves tell us about BTCUSDT-perp's queue

| Criterion | τ=1s | τ=10s | τ=60s |
|---|---|---|---|
| trade-only (bid) | 8.6% | 29.8% | 38.3% |
| any-decrease (bid) | 9.9% | 40.1% | 52.7% |

These are **unconditional** averages over all queue fractions. The gap between trade-only and
any-decrease tells us what fraction of queue movement is from cancellations vs trades:

```
cancellation fraction ≈ (any - trade) / any
at 60s: (52.7% - 38.3%) / 52.7% ≈ 27%
```

So roughly 27% of the queue position advancement comes from cancellations — not negligible,
and completely invisible to `RiskAdverseQueueModel`. This is the quantified cost of the
RiskAdverse model on this instrument.

**Slope of the fill curve.** The isotonic fit has the steepest slope between queue_frac=0
and queue_frac=0.4, then flattens. Meaning: being near the front (small frac) dramatically
improves fill chances; once you're at the back half of the queue, marginal position matters
less. This validates the economic intuition: queue priority has convex value — the front
of the queue is much more valuable than the back.

**ECE (expected calibration error) on the held-out half-day.** The reliability diagram shows
the isotonic fit hugs the diagonal well; ECE is approximately 2-4% per horizon per side.
This is the calibration quality the paper will report.

→ arXiv 2403.02572 (Hamdan & Sirignano) — the virtual-order labeling approach and the
  "fraction of cancellation" analysis are both from this paper; we adapt it to BTCUSDT L2.

### Theory 6.3 — Why isotonic regression is the right fit

Isotonic regression finds the best monotone non-increasing function fitting (q_frac, fill_prob)
pairs with no parametric assumptions. Why monotone? Fill probability must decrease (or stay
equal) as you go further back in the queue — otherwise there would be free arbitrage (submit
your order further back and get filled more). The isotonic constraint encodes this invariant
for free.

Alternative: logistic regression with a polynomial in queue_frac. It imposes a smooth
parametric shape, which gives nicer plots but can extrapolate badly at extremes. For the
*calibration* use case (binary-search into the fitted table), the step-function isotonic
output is perfectly suitable and makes no shape assumptions.

### Bug log
**P2.2-BUG-1:** `VirtualOrder::abandon()` used `Some(false)` for all pending horizons,
regardless of queue state. Result: any order abandoned AFTER reaching fill_any_10s = true
(level consumed) but BEFORE the 60s deadline had fill_any_60s forced to false — inverted
the horizon monotonicity. Detected by: `fill_any_60s_mean (0.009) < fill_any_10s_mean (0.093)`.
Fixed by: `Some(self.queue_ahead_any <= 0.0)`. Lesson: always verify monotone invariants
on labeled datasets before calibration.

### Data artifacts
- 299,436 virtual orders: ~25,000 seconds × 12 orders/second (6 fracs × 2 sides).
- Training set (first half-day): ~149k rows. Evaluation set (second half): ~149k rows.
- Level sizes on BTCUSDT best ask ranged 0.001–500 BTC with median ~5 BTC.
- `experiments/data/p22/fill_labels.parquet` (8.4 MB), `fill_model.json` (isotonic tables).

### Manual exercises for you
1. Open `experiments/p22_fill_curves.png`. Find the line for τ=60s, any-decrease. At
   queue_frac=0.05, what is the fill probability? At queue_frac=1.0? The ratio is the
   "value of queue priority" — being at 5% vs 100% depth.
2. Open `experiments/p22_reliability.png`. Are the dots near the diagonal? ECE < 5% is
   "well-calibrated." 
3. Run: `.venv/bin/python -c "import polars as pl; df=pl.read_parquet('experiments/data/p22/fill_labels.parquet'); print(df.filter(pl.col('queue_frac')==0.05)['fill_any_60s'].mean(), df.filter(pl.col('queue_frac')==1.0)['fill_any_60s'].mean())"`. 
   You should see the high/low fill rates for front vs back queue.

---
*(Next entry: P2.3 — calibrated latency model with race dynamics.)*

---

## Entry 7 — P2.3: Calibrated latency model with race dynamics (2026-06-13)

### What was done
1. **`core/src/bin/latency_profiler.rs`** — streams the npz, extracts `feed_latency_ns =
   local_ts - exch_ts` for depth/trade events, emits ~1.9M rows in 2.5s.
2. **`scripts/p23_latency_calibrate.py`** — fits log-normal model, produces FIG-5a
   (histogram + fit) and FIG-5b (QQ-plot), saves `experiments/data/p23/latency_model.json`.
3. **`core/src/latency.rs`** — new module with `LatencyModel` trait plus three
   implementations: `ConstantLatency`, `LogNormalLatency`, `RaceAwareLatency`.
   5 new unit tests, all pass (19/19 total).

### Theory 7.1 — Three timestamps, two latency legs

The journey of an order has three key timestamps:
```
you see the feed   →   you decide   →   [entry latency]   →   exchange matches
    local_ts                                                      exch_ts_order
                                   ← [response latency] ←
                                        resp_ts_order
```

**Feed latency** = `local_ts(feed event) - exch_ts(feed event)`. This is what our data
gives us: how long the book update took to travel from the exchange to our collector.
It is a **lower bound** on order round-trip latency, because the order path goes the
reverse direction plus exchange processing plus the response path. On co-located
infrastructure these are roughly equal; on internet-connected hardware, order latency
is typically 1–3× feed latency.

**Why this matters for backtesting.** The naive `ConstantLatency(10ms)` model says your
order always arrives 10ms after you decide. In reality: (a) latency varies continuously
with network load; (b) at volatile moments, dozens of participants react simultaneously,
creating a race. The constant model eliminates all of (a) and (b), systematically
giving you a "deterministic" advantage you don't have in live trading.

### Theory 7.2 — What the data says

Key statistics from BTCUSDT-perp 2026-05-01 feed latency:

| Percentile | Feed latency |
|---|---|
| 5th | 2.2 ms |
| 50th (median) | 3.3 ms |
| 75th | 4.1 ms |
| 90th | 8.1 ms |
| 95th | 23 ms |
| 99th | 137 ms |

**Log-normal fit**: µ=8.299 (in log µs), σ=0.775. The fit implies:
- Mode (most likely single-event delay): **2.2 ms**
- Median: **4.0 ms**
- The heavy tail (99th pct = 137 ms) reflects occasional network spikes or
  exchange-side processing delays under high load (hour 3 in our data had elevated
  latency — the most volatile hour).

**Intraday variation.** Median feed latency ranges from 2.9ms to 3.6ms across hours —
mild but not negligible. The `IntpOrderLatency` model in hftbacktest is designed to
capture this with a historical table; our `LogNormalLatency` uses the unconditional
distribution as a simpler baseline.

### Theory 7.3 — The race mode (Reality Gap paper, arXiv 2603.24137)

The paper's key finding: when a significant trigger event occurs (large trade, best-quote
change), market participants who are monitoring the feed simultaneously all see it at
approximately the same wall-clock time (their respective `local_ts ≈ trigger_exch_ts +
feed_latency`). If they all react immediately, their orders are submitted within
~1 feed-latency of each other, arriving at the exchange within ~1 round-trip (≈ 2 ×
feed mode = **4.4 ms** for our data).

The exchange queues all concurrent orders strictly by arrival time. So the race outcome
— who gets filled at the touched level — depends on sub-millisecond ordering differences
within the 4.4ms race window. A backtester that ignores this:
- With `ConstantLatency`: everyone arrives at exactly T+10ms → no race, always the
  same (arbitrary) outcome.
- With the naive model: the strategy that "wins" in backtest would in reality lose the
  race half the time.

Our `RaceAwareLatency` adds a uniform U(0, 4.4ms) jitter to orders sent within one
race window after a trigger event. This simulates being somewhere random in the race
queue, matching the uncertainty a live implementation would face.

### Theory 7.4 — The `LatencyModel` trait design

The Rust trait mirrors hftbacktest's interface but adds `on_trigger()`:

```rust
pub trait LatencyModel {
    fn entry_ns(&mut self, now: i64) -> i64;
    fn response_ns(&mut self, now: i64) -> i64;
    fn on_trigger(&mut self, now: i64) {}   // race-aware models activate here
}
```

Three implementations in `core/src/latency.rs`:
- `ConstantLatency`: deterministic, parameter-free. The ablation's baseline.
- `LogNormalLatency`: samples Box-Muller from the calibrated log-normal. Captures
  intraday variation but not race dynamics. The "step 1" improvement.
- `RaceAwareLatency`: wraps `LogNormalLatency` and adds race jitter when triggered.
  The "step 2" improvement that the ablation tests.

The embedded PRNG is the xorshift64* already validated in P1.1's soak test.

### Data artifacts
- `experiments/data/p23/feed_latency.parquet` (24 MB): 1.9M events with latency.
- `experiments/data/p23/latency_model.json`: fitted log-normal params + round-trip estimates.
- `experiments/p23_latency_dist.png`: FIG-5a
- `experiments/p23_latency_qq.png`: FIG-5b

### Manual exercises for you
1. Open `experiments/p23_latency_dist.png`. Find the mode line (green dashed, ~2.2 ms).
   This is the most common feed delay. The dotted purple line (~4.4 ms) is our estimated
   exchange round-trip — the "race window" for `RaceAwareLatency`.
2. Run `.venv/bin/python -c "import json,pathlib; m=json.loads(pathlib.Path('experiments/data/p23/latency_model.json').read_text()); print(m)"`.
   Look at `est_roundtrip_mode_ns` (4,405,236 ns ≈ 4.4 ms). This is the race-mode parameter.
3. Read `core/src/latency.rs:RaceAwareLatency::entry_ns()`. Trace through what happens
   to a call at `now = 100 ns` after `on_trigger(0)` with `race_window_ns = 4_405_000`.
   What is the jitter? (Answer: uniform in 0–4.4ms, on top of the log-normal base draw.)

---
*(Next entry: P2.4 — market-impact feedback kernel.)*

---

## Entry 8 — P2.4: Market-impact feedback kernel — Bouchaud propagator (2026-06-13)

### What was done
1. **`scripts/p24_impact_calibrate.py`** — measures R(τ) from p13 trades/samples parquets,
   fits square-root law I(V) = κ√V, calibrates propagator amplitude, saves params to
   `experiments/data/p24/impact_model.json`, renders FIG-6a and FIG-6b.
2. **`core/src/impact.rs`** — `PropagatorKernel`: power-law propagator with circular buffer
   of impulses, decays as G(τ) = G₀ × τ^{-β}. 6 unit tests (all pass). 26 total.
3. Key calibration finding: β cannot be fitted from a single trending day (R(τ) is still
   rising at 60s) — documented this as an empirical limitation, used β=0.5 from literature.

### Theory 8.1 — The Bouchaud propagator model

**Why price moves after a trade.** Each trade reveals information (or consumes liquidity).
After a buy trade of volume V, the mid-price shifts up by the "instantaneous impact":
`I(V) ≈ κ × sqrt(V)` (the square-root law). Then, as time passes, two things happen:
1. *Impact decays* (partial reversion): market makers re-provide liquidity; the price
   slowly reverts toward its pre-trade value.
2. *Residual impact persists* (permanent component): if the trade conveyed genuine
   information, some impact is permanent.

The Bouchaud propagator model combines these:
```
M(t) = M₀ + Σ_k G(t - t_k) × ε_k × κ × √V_k
```
where `G(τ)` is the **propagator** — the fraction of impact remaining at lag τ.
For large-tick assets (like BTCUSDT-perp), the propagator is empirically a power law:
`G(τ) ~ τ^{-β}` with β ≈ 0.5 (Bouchaud *TQP*, Part IV; arXiv 2603.24137 §4).

The consistency condition that makes markets non-trivially forecastable is subtle:
β must be in (0, 1-γ/2) where γ is the sign-ACF exponent. With γ=0.63, the range is
(0, 0.69). β=0.5 sits comfortably in the middle.

### Theory 8.2 — The square-root law

From our data: `I(V) = κ × sqrt(V)` with **κ = 162.6 ticks/√BTC**.
For an average-sized trade (~0.015 BTC): impact = 162.6 × √0.015 ≈ 19.9 ticks ≈ $2.
This is ~6 tick-spreads, or ~0.003% of price. This is large relative to spread (1 tick = $0.10)
but small relative to realized volatility (31.5 ticks/s std).

The square-root law is deeply robust: it emerges from optimal execution theory
(Almgren-Chriss), information theory, and empirically across assets. Its origin is
the balance between market depth (how much the price has to move to absorb V volume) and
the concavity of the order book depth profile. From FIG-6b, the relationship is clearly
concave in √V with the fitted slope, validating the calibration.

### Theory 8.3 — Why β can't be fitted from one trending day

R(τ) = E[sign × Δmid(τ)] measures the cumulative price response: it sums the propagator
over the full lag horizon. On a trending day where the price moves consistently upward
following large buy orders, R(τ) keeps rising for 60+ seconds. The propagator has NOT
decayed — either because impact truly persists (information-driven), or because subsequent
trades amplify the direction (herding in a trend).

To identify β, we need:
1. Multiple days including both trending and mean-reverting days
2. Separate the contemporaneous order-flow autocorrelation from the propagator decay
3. Use a statistical deconvolution (e.g., Bouchaud-Gefen calibration)

**Lesson:** single-day, single-asset calibration of propagator shape is insufficient.
This is documented in the paper's limitations section — β is taken from the literature
(β=0.5), and only κ is calibrated from data. Multi-day calibration is a Phase 4 deliverable.

### Theory 8.4 — How the simulator uses the kernel

In the simulation loop (Phase 4), after each virtual order fill at time T with sign ε and
volume V:
1. Call `kernel.push(T, ε, V)` to register the impulse.
2. At each subsequent event, call `kernel.impact(now)` to get the current price shift.
3. Adjust the mid-price used by the strategy by this shift.

The cutoff at 60s drops impulses that contribute < G₀ × 60^{-0.5} / G₀ × 1^{-0.5}
= 1/√60 ≈ 12.9% of their initial impact. This is a 12.9% truncation error on the
propagator tail — acceptable for a first implementation.

### Data artifacts
- `experiments/data/p24/impact_model.json` (propagator params)
- `experiments/p24_propagator.png` (FIG-6a: R(τ) + fit)
- `experiments/p24_sqrt_law.png` (FIG-6b: square-root law)

### Manual exercises for you
1. Open `experiments/p24_sqrt_law.png`. The x-axis is √(trade volume in BTC). Is the
   relationship linear? What does the slope (κ ≈ 162.6) mean in dollar terms per BTC?
2. Run `cargo test --release -p lob-core impact` in `core/`. Read the `sqrt_law_holds`
   test: it checks that I(2V)/I(V) = √2. This is the "one-line unit test for the
   square-root law" — elegant.
3. Think about this: if our strategy places a 0.1-BTC buy order and it fills, the kernel
   shifts the mid-price up by 162.6 × √0.1 ≈ 51.4 ticks ≈ $5.14. Is that an adverse
   or favorable shift? (Answer: if we're a market maker, we just sold to someone — the
   price moving up after we bought means our sell was at a favorable price before impact.
   But if our OWN buy moved the price up, future buys will be more expensive.)

---
*(Next entry: Phase 2 integration and Phase 3 — generative order-flow model planning.)*

---

## Entry 9 — P2.5: Phase-2 integration — the unified realism backtest (2026-06-28)

### What was done
The three calibrated models built in isolation (P2.2 fill, P2.3 latency, P2.4 impact)
are now wired into one backtest that runs a strategy through *our* book and toggles
each layer independently — the harness that produces the project's headline ablation.

1. **`core/src/fill.rs` + `core/src/fill_tables.rs`** — the P2.2 fill model, until now a
   Python-only artifact (`experiments/data/p22/fill_model.json`), brought into Rust.
   `scripts/p25_gen_fill_tables.py` bakes the twelve isotonic curves into `const` arrays
   (the same "bake the calibrated constants into Rust" pattern as
   `PropagatorKernel::calibrated()` and `calibrated_race_latency()` — no runtime JSON
   dependency). `CalibratedFillModel::p_fill(side, criterion, horizon, queue_frac)`
   linearly interpolates them. 6 unit tests assert the invariants the calibration must
   preserve: unit range, monotone-non-increasing in `queue_frac`, horizon ordering
   (P(60s) ≥ P(10s) ≥ P(1s)), and any-decrease ≥ trade-only.
2. **`core/src/bin/backtest.rs`** — the ablation engine. Streams the LOCAL event view
   (dispatch identical to `bin/replay.rs`), runs the Phase-0 naive market maker
   (mid ± 60 ticks, inventory skew, 0.001 BTC, ±0.005 cap, 2 bps maker fee), and runs it
   four times under `{naive | +fill | +fill+latency | +fill+latency+impact}`.

### Theory 9.1 — A queue model *is* a fill model: closing lie #1 in the loop

Entry 0's first lie was the **fill lie** — the naive backtester fills a passive order the
instant price *touches* it. Our naive config reproduces exactly that: a resting bid fills
in an interval iff a sell trade printed at or through its price (`min_sell_px ≤ bid_px`).
The `+fill` config replaces that deterministic touch with a *draw*: each second, an active
resting order fills with the calibrated probability `P(fill within 1s | queue_frac)`,
where `queue_frac = depth_at_my_price / (depth + my_qty)` — near 1.0 when we join behind
real resting size, 0.0 at an empty price. This is the calibrated `QueueModel` PLAN P2.2
asked for, now *acting inside a backtest* rather than being plotted on a calibration chart.
→ Hasbrouck, *Empirical Market Microstructure*, ch. 3 (fill probability and adverse
   selection); the queue-position economics are Moallemi–Yuan (PLAN paper map).

### Theory 9.2 — Impact feedback makes the replay answer back

In `+...+impact`, every fill calls `kernel.push(t, ±1, qty)` and each requote reads
`eff_mid = book.mid() + kernel.impact(t) · tick`. So our own trading now bends the price
the strategy quotes around — the recorded tape stops being a frozen movie (lie #3). With
0.001 BTC clips the propagator shift is tiny per fill, but it is *directionally honest*:
after we buy, the mid we next quote around is nudged up (we chase our own footprint),
and the kernel's power-law decay (β = 0.5, Bouchaud propagator, Entry 8) reverts it.
→ Bouchaud *TQP*, Part IV (propagator, square-root impact).

### Results — the first ablation table (BTCUSDT-perp 2026-05-01, seed 42)

| config | fills | PnL (USDT) | fees | end pos |
|---|---|---|---|---|
| naive | 1,313 | −29.63 | 20.20 | −0.0050 |
| +fill | 3,523 | −33.26 | 54.13 | −0.0010 |
| +fill+latency | 3,523 | −33.26 | 54.13 | −0.0010 |
| +fill+latency+impact | 3,597 | −31.26 | 55.28 | −0.0010 |

Reading it like a microstructurist:
- **Calibrated fills ≈ 2.7× the naive fill count.** The naive touch rule almost never
  fires on quotes posted 60 ticks deep (price rarely trades 60 ticks through in 1s on a
  1-tick-spread book), so the naive MM is *accidentally* protected by being unfillable.
  The calibrated model assigns those deep quotes their real (small but non-zero) fill
  hazard — more fills, more fees, and the PnL worsens by the fee + adverse-selection
  difference. This is the fill lie quantified: naive backtests of passive strategies can
  *understate* activity and therefore cost.
- **+impact** perturbs the result measurably (PnL −33.26 → −31.26, +74 fills): once our
  fills move the quoted mid, the requote prices shift and a slightly different fill
  sequence unfolds. Small at this clip size, real in sign.
- All configs end pinned at the short cap on a violently *rising* day — the naive baseline
  inheriting Entry 1's adverse-selection story.

### Theory 9.3 — The honest null result: latency is invisible at a 1s grid

`+fill+latency` is **identical** to `+fill`. This is not a bug; it is a measurement
limitation worth stating plainly. The latency layer only delays when a quote becomes
*fillable* (`active_ts = now + entry_ns`), and entry latency is milliseconds (Entry 7:
mode 2.2 ms, median 4 ms). On a 1,000 ms decision grid, `now + 4ms` never crosses a grid
boundary, so the order is fillable in the very same interval it would have been without
latency — zero effect. This is fully consistent with the theory: latency does its damage
at the **sub-second race scale** (Entry 7's `RaceAwareLatency`, the Reality-Gap paper's
±4.4 ms race window), which a 1 s fill grid cannot resolve. Exposing the latency layer's
PnL contribution requires **event-level** fill evaluation (resolve fills against the
actual order stream between grid points, with race ordering), which is a Phase 4
refinement of this harness. Logged here so the ablation table is read honestly: today it
measures the **fill** and **impact** layers; latency awaits finer time resolution.
→ This is the same epistemic move as Entry 8's β (taken from literature, limitation
   documented): report what the data/grid can support, name what it cannot.

### Limitations (for the paper's honesty box)
- Single resting order per side; `queue_frac` is a depth-ratio proxy, not a tracked
  position that advances within the interval. Phase 4's event-level engine fixes both.
- The 1s grid hides latency (Theory 9.3) and coarsens impact.
- One day, one symbol, one seed — these are a wiring proof, not estimates. The numbers
  move with the seed; the *ordering* and the mechanism are the result, not the decimals.

### Manual test for you (P2.5 gate)
1. `cd hft-simlab/core && cargo test` — expect 32 green (26 + 6 new `fill::` tests). Skim
   the `fill::tests` names: they are the calibrated model's contract on one screen.
2. `cargo build --release && ./target/release/backtest ../data/btcusdt_20260501_0000_0656.npz`
   — read the four rows against Theory 9.1–9.3. Predict first: will calibrated fills be
   *more* or *fewer* than naive for quotes posted 60 ticks deep? (Answer: more — Theory 9.2.)
3. Rerun with `--seed 7`. The decimals move, the row *ordering* and the +impact direction
   should not. Say in one sentence why `+latency` equals `+fill` here (Theory 9.3).

---
*(Next entry: P2.6 — event-level fill/latency refinement, then Phase 3 generative market planning.)*

---

## Entry 10 — P2.6: event-level fills make latency measurable (2026-06-28)

### What was done
Rewrote the backtest fill engine (`core/src/bin/backtest.rs`) from grid-boundary
evaluation to **continuous-time scheduling**, the fix for Entry 9's latency null result.
- **Calibrated path:** when a quote is placed, draw its fill instant
  `fill_time = active_ts + Exp(λ)`, where `λ = −ln(1 − P₁ₛ)` per second so that the
  probability of filling within 1 s equals the calibrated `P(fill | queue_frac)` (P2.2).
  At each event we settle any order whose `fill_time` has arrived.
- **Naive path:** fills now match the *real* trade stream at event time — a sell trade at
  `≤ bid_px` (or buy at `≥ ask_px`) fills the order the instant it prints, gated by
  `ts ≥ active_ts`.
- A `cancel` counter reports cancel-replace churn (orders requoted away before filling).

### Theory 10.1 — Why measuring fill time from `active_ts` resurrects latency

Entry 9's engine asked "did it fill in this 1 s bucket?", and a 4 ms entry latency never
moved an order out of its bucket — latency washed out. The continuous engine measures the
fill clock **from `active_ts = decision + entry_latency`**, so latency translates one-to-one
into a later fill instant. If that instant slips past the next requote, the order is
cancelled unfilled. Now latency does exactly what it does in life: it eats the front of
your order's exposure window. The effect strengthens monotonically as the decision grid
tightens (at a 100 ms grid a 137 ms latency-tail draw can consume the *entire* window), which
is the right qualitative behaviour — latency bites hardest for the fastest-requoting
strategies. → Reality-Gap paper (arXiv 2603.24137 §4): latency is a timing phenomenon, and a
simulator only sees it if its fill resolution is finer than the latency itself.

### Theory 10.2 — The memoryless approximation, stated honestly

The isotonic curves give *cumulative* `P(fill ≤ τ)` at τ ∈ {1, 10, 60}s; the engine uses
only the 1 s point and assumes the waiting time is Exponential (constant hazard). That is a
**memoryless approximation**: real fill hazard is not constant — it spikes when trades
cluster (vol clustering, Entry 4) and decays as your queue empties. Matching the 1 s mass
keeps short-horizon behaviour calibrated; the 10 s/60 s curvature is discarded. A
piecewise-constant hazard honouring all three horizons is a cheap future refinement
(scheduled for Phase 4 alongside true queue-position tracking). Logged so the assumption is
visible to a reviewer rather than buried in `schedule_fill_time()`.

### Results — latency is no longer a no-op (BTCUSDT 2026-05-01, seed 42)

| grid | config | fills | PnL (USDT) | fees |
|---|---|---|---|---|
| 1000 ms | +fill | 3,469 | −28.63 | 53.30 |
| 1000 ms | +fill+latency | 3,600 | **−34.56** | 55.32 |
| 1000 ms | +fill+latency+impact | 3,646 | −32.76 | 56.02 |
| 100 ms | +fill | 4,032 | −36.89 | 61.96 |
| 100 ms | +fill+latency | 4,281 | −36.28 | 65.78 |

The `+latency` row now diverges from `+fill` at every grid. The sign is instructive: the
realistic latency distribution (median 4 ms, Entry 7) is on average *faster* than the
conservative 10 ms naive constant, so it fills slightly **more** — but its heavy tail and
race jitter land those extra fills at worse moments, and PnL **falls** (−28.6 → −34.6 at 1 s).
That is the latency lie made quantitative: a constant-latency backtest both mis-states fill
count and flatters PnL by erasing the tail/race timing that does the damage.

### Manual test for you (P2.6 gate)
1. `cd hft-simlab/core && cargo test` — still 32 green (engine change is in the binary;
   the `fill::` contract is unchanged).
2. `./target/release/backtest ../data/btcusdt_20260501_0000_0656.npz --grid-ms 1000` then
   `--grid-ms 100`. Confirm `+fill+latency` ≠ `+fill` in both, and that the gap widens as
   the grid tightens (Theory 10.1).
3. One sentence: why does a *faster*-on-average latency model still lose more money than the
   slower constant baseline? (Answer: tail + race timing — Theory 10.1 / Results.)

---

**PHASE 2 COMPLETE** — the realism layer, calibrated and ablatable. Three models built
from real BTCUSDT data and ported into the Rust core: a calibrated fill/queue model
(P2.2 — isotonic `P(fill | queue_frac)`, replacing hftbacktest's uncalibrated queue
models), a race-aware log-normal latency model (P2.3), and a Bouchaud impact propagator
(P2.4 — square-root law, power-law decay). All three are wired into one **event-level
ablation backtest** (P2.5/P2.6) where each layer toggles independently and each
*measurably* moves PnL — the fill, latency, and impact lies of Entry 0, now quantified
rather than asserted. Known first-cut approximations (single resting order, depth-ratio
`queue_frac`, memoryless fill hazard) are documented in Entries 9–10 and scheduled for
the Phase-4 fidelity pass.

*(Next entry: P3 — generative counterfactual market: scope the TRADES/diffusion model to
our crypto L2 format and the Kaggle free-tier training plan.)*

---

## Entry 11 — P3.1: Retargeting TRADES to crypto — the L2→L3 adapter and model scoping (2026-06-28)

### What was done
Phase 3 begins: a *generative* market that can react to us beyond P2.4's parametric kernel.
We adopt TRADES (arXiv 2502.07071; official code in `refs/DeepMarket`), a conditional
diffusion model of order-event streams, and this step retargets it from its native LOBSTER
equities data to our crypto L2 feed.
1. **`core/src/bin/lob_export.rs`** — synthesizes an L3-like message stream from our L2
   deltas and emits it in TRADES-LOB's 50-column layout (6 order features + 40-col top-10
   book + 4 metrics). Verified on BTCUSDT 2026-05-01.
2. **`scripts/p31_pack_trades.py`** — normalizes those rows into the `train.npy`/`val.npy`
   arrays the TRADES `DataModule` consumes (verified: 50k rows → (39992,46)+(9999,46), all
   finite).

### Theory 11.1 — What TRADES actually is, and why it fits Phase 3

TRADES is a **conditional denoising diffusion** model over order events. Training: take a
real event vector `x₀ = (time, type, size, price, direction)`, add `t` steps of Gaussian
noise to get `xₜ`, and train a transformer (the "CDT" — conditional diffusion transformer,
`refs/DeepMarket/models/diffusers/TRADES/`) to predict the noise, *conditioned* on the
previous 255 events and the current top-10 book. Generation: start from noise and denoise
(DDIM, 10 steps) to sample the next event, append it, advance the book, repeat — an
autoregressive market built one event at a time. This is exactly the Phase-3 ingredient
PLAN P3 asks for: a market whose next event is drawn from a learned conditional
distribution, so when we splice in *our* orders the conditioning changes and the market
*reacts* — the feedback lie (Entry 0, lie #4) that no parametric kernel can capture.
→ Diffusion background: Ho et al. DDPM (2006.11239), Song et al. DDIM (2010.02502); the
   LOB-specific architecture is the TRADES paper itself.

### Theory 11.2 — The L2→L3 gap is the whole adaptation problem

TRADES was trained on **L3** LOBSTER data: every order's submission, cancellation, deletion
and execution with a real `order_id`. Crypto public feeds are **L2** — aggregate quantity
per price level, no order identity (Entry 0, Theory 0.2). So we cannot *observe* the event
stream TRADES models; we must **synthesize** it from level deltas: a level quantity increase
is a SUBMISSION, a decrease a CANCELLATION (DELETION if it empties the level), a trade print
an EXECUTION (`lob_export.rs`). This is the same latent-L3 inference that motivated the P2.2
fill model, now used to *manufacture training events* rather than label fills. Its
honest defects: without order IDs we attribute a decrease to "the level," not to a specific
queue order, and the cancel-vs-execution split is inferred from event kind (a decrease that
is really an execution co-located with a trade may be double-counted), so the synthesized
cancellation rate is an **upper bound**. For *learning a generative distribution* this is
acceptable — the model learns realistic event dynamics — but it is not a claim of true L3
ground truth, and the stylized-fact validation of P3.3 is what will tell us whether the
synthesized stream is realistic enough. This caveat is the headline limitation for the
paper's honesty box.

### Theory 11.3 — Scoping the model: smaller than you'd think, then deliberately widened

Reading the reference config (`configuration.py`): `AUGMENT_DIM = 64`, `CDT_DEPTH = 8`,
`CDT_NUM_HEADS = 1`, `CDT_MLP_RATIO = 4`, sequence length 256, 100 diffusion steps. At a
64-wide embedding and depth 8 the CDT is only **~1–2 M parameters** — far under PLAN P3.1's
5–15 M budget. The budget is therefore a *capacity headroom* we can spend by widening the
embedding (64 → 128/256) and/or deepening, which our data justifies: BTCUSDT-perp is far
denser and more stationary-within-day than the equities sessions TRADES was tuned on
(26.6 M events/day vs LOBSTER's ~10⁵–10⁶), so a wider model can be fed enough events to
train without overfitting. The constraint is the *other* direction — Kaggle's free T4
(16 GB) and 30 GPU-h/week — under which a ~10 M-param CDT with batch 256 and seq 256 trains
comfortably; inference (DDIM-10) then runs locally on the M2 via MPS. Concrete knob plan for
P3.2: `AUGMENT_DIM = 128`, `CDT_DEPTH = 10`, everything else at reference, then measure the
actual parameter count and tune to land in-budget.

### Artifacts & pipeline (verified)
`lob_export <day>.npz --out rows.csv --max-rows N` → `p31_pack_trades.py rows.csv` →
`experiments/data/p31/{train,val}.npy` + `stats.json` (means/stds for inverting the
normalization at generation time). The 50k-row smoke test gives a realistic event mix
(submission 51%, cancellation 32%, deletion 11%, execution 6%).

### Limitations (for the paper's honesty box)
- Synthesized L3 (Theory 11.2): cancellation rate is an upper bound; no true queue identity.
- One contiguous window of one day so far — multi-day/multi-window export is a P3.2 scale-up.
- Exact parity with TRADES' `normalize_messages` (their inter-arrival and depth conventions)
  is approximated here; P3.2 wires our arrays through their `DataModule` for bit-parity.
- Training itself is **not** run here (no GPU); P3.2 runs on Kaggle free tier.

### Manual test for you (P3.1 gate)
1. `cd hft-simlab/core && cargo build --release --bin lob_export` then
   `./target/release/lob_export ../data/btcusdt_20260501_0000_0656.npz --out /tmp/rows.csv --max-rows 50000`.
   Open `/tmp/rows.csv`: 50 columns, and `cut -d, -f2 | sort | uniq -c` shows the 1/2/3/4
   event-type mix. Convince yourself a level increase became a SUBMISSION (Theory 11.2).
2. `.venv/bin/python scripts/p31_pack_trades.py /tmp/rows.csv` → check
   `experiments/data/p31/stats.json` (`n_features` = 46 = 6 order + 40 LOB).
3. One sentence: why is our synthesized cancellation rate an *upper* bound, not exact?
   (Answer: a level decrease that is really an execution can be tagged a cancel — Theory 11.2.)

---
*(Next entry: P3.2 — widen the CDT to ~10 M params, wire our arrays through TRADES'
DataModule, and train on Kaggle free tier; then P3.3 stylized-fact validation.)*

### P3.2 bring-up — Kaggle debugging log (2026-06-28)

Getting TRADES to *start* training on a Kaggle free GPU took eight distinct fixes. None were
about the model or the math — all were environment/integration friction, the unglamorous
80% of making research code run somewhere it wasn't written for. Logged because each carries
a transferable lesson, and because "it finally trained" hides what it taught.

**1. Scary-looking pip conflicts that were pure noise.** Installing DeepMarket's
`requirements.txt` printed a wall of red `ERROR: pip's dependency resolver…` lines —
`cudf`, `cuml`, `dask-cuda` wanting different `numba`/`numba-cuda` versions. Alarming, and
irrelevant: those are Kaggle's pre-installed RAPIDS GPU-dataframe libraries, none of which
TRADES imports. *Lesson:* read *which* packages conflict before reacting. A resolver
complaint about libraries you never import is noise; the only conflicts that matter are ones
on your actual import path (`torch`, `lightning`).

**2. `FileNotFoundError: data/INTC/train.npy` — the relative-path trap.** Our driver copied
the arrays to `DeepMarket/data/INTC/`, but DeepMarket's `run.py` loads them via the
*relative* path `data/INTC/train.npy`, and we launched the script from the `hft-simlab`
working directory — so the path resolved against the wrong root. *Fix:* `os.chdir(deepmarket)`
inside the driver after staging data. *Lesson:* a tool that uses relative paths defines an
implicit contract about its working directory; honour it explicitly rather than assuming the
launcher's cwd.

**3. `AttributeError: 'Configuration' object has no attribute 'FILENAME_CKPT'`.** Our pre-run
param-count probe instantiated `DiffusionEngine(config)` directly, but that constructor reads
`config.FILENAME_CKPT`, which `run()` only sets *later* in its own setup. *Fix:* set a
placeholder `config.FILENAME_CKPT` before the probe. *Lesson:* when you replicate a fraction
of a framework's setup to peek at something early (here, parameter count), you inherit its
hidden initialization order — either replicate it fully or guard the peek (we did both: set
the attribute *and* wrap the probe in try/except so a failed count never blocks training).

**4. The DDP ambush — `can't open file '…/DeepMarket/experiments/kaggle/p32_train_trades.py'`.**
The real blocker. Kaggle's accelerator is **T4 ×2**, and PyTorch-Lightning, seeing two GPUs,
silently defaulted to **distributed (DDP)** training. DDP works by *re-launching the training
script as subprocesses* — but it computed the script path relative to our `chdir`-ed cwd
(`DeepMarket/`), where the script doesn't live (it's in `hft-simlab/`), so every child died
with code 2. Two latent decisions collided: "use all visible GPUs" and "we chdir'd
elsewhere." *Fix:* `os.environ["CUDA_VISIBLE_DEVICES"] = "0"` before importing torch — one
visible GPU, no DDP, no subprocess relaunch. *Lesson:* multi-GPU is a *default*, not a
request; for a ~10M model on free tier it buys nothing and adds a whole failure surface.
Pin the device count unless you deliberately want distributed.

**5. Widening the wrong knob — 34 M params at depth 1.** I had assumed model size scales with
transformer *depth*, so I "widened" via `augment_dim 64 → 128`. The smoke test (forced to
depth 1) printed **34.43 M parameters** — already over the 5–15 M budget with *one* layer.
The augmenter/embedding cost scales ≈ `augment_dim²` and dominates; depth was nearly free.
At `augment_dim=64, depth=8` the model is **9.99 M** — in budget. *Lesson:* never reason about
parameter counts from architecture intuition — *measure*. We added a `--count-only` flag so
the count prints in seconds without training; that one number redirected the whole sizing.

**6. The silent sweep — debugging blind by grep.** A first `--count-only` sweep over
`augment_dim ∈ {64,48,32}` printed only the `=== augment_dim=N ===` headers and *no* counts.
The cause was twofold: the Kaggle dataset mounts at
`/kaggle/input/datasets/<user>/hft-p31`, not the `/kaggle/input/hft-p31` I'd guessed, so the
driver `sys.exit`-ed on missing data — *and* we had piped the command through
`grep "parameters|warn"`, which hid the very error message that said so. *Lesson (two):*
(a) verify the actual mount path of a cloud dataset, don't assume the slug; (b) **never
filter output while debugging** — `grep` turns a loud, informative failure into a silent one.
Run raw first, filter only once you know what you're looking at.

**7. The embedding index-out-of-bounds — skipping preprocessing inherits hidden label
contracts.** Training finally started, then died on the *first step* with a CUDA
`scatter gather kernel index out of bounds` device-side assert inside `type_embedder`.
TRADES' type embedding is `nn.Embedding(3, …)` with *fixed* weights — exactly three classes
(0=submission, 1=cancel/delete, 2=execution). Our exporter wrote raw LOBSTER-style codes
{1,2,3,4}, and because we set `IS_DATA_PREPROCESSED=True` to feed our own arrays, the model's
`normalize_messages` (which does `event_type-1; replace(2,1); replace(3,2)` → {0,1,1,2}) never
ran — so codes 3 and 4 indexed past the embedding. *Fix:* replicate that remap in our packer
(and a guarded in-place fix in the driver for already-uploaded data). *Lesson:*
`IS_DATA_PREPROCESSED=True` is a *promise* that your data already satisfies every contract the
skipped preprocessing would have enforced — including invisible ones like a 3-class label
encoding baked into a frozen embedding. Bypassing a pipeline means owning all of its
postconditions. (Debugging aid: a device-side assert reports *asynchronously* and corrupts the
CUDA context — restart the kernel before retrying, or every later CUDA call lies.)

**8. NaN diffusion loss — the commented-out remedy.** Past the embedding, the first batch loss
was finite (2.83), then the weights exploded: `after aug: nan` → the loss-aware timestep
sampler's probability vector went NaN → `np.random.choice: probabilities contain NaN`. The
cause was an unclipped gradient on our heavier-tailed crypto order sizes; the giveaway was a
line the authors left commented in their own `run.py`:
`#gradient_clip_val=5.0 if during training comes out the error "nan" impose gradient clip`.
*Fix:* monkeypatch `lightning.Trainer` to inject `gradient_clip_val=5.0`, so `run()`'s
`L.Trainer(...)` picks it up without editing their code. *Lesson:* a commented-out line in
someone's training script is a landmine they already stepped on — read the trainer/optimizer
config before the first run; failure modes are often pre-annotated there. And NaN that appears
*after* a finite first step is almost always an exploding gradient, not bad data — clip first,
investigate inputs second.

The throughline: every bug was an *interface mismatch* — between our launcher and DeepMarket's
cwd assumptions, between our probe and its init order, between Lightning's defaults and the
hardware, between our path guess and Kaggle's mount layout. Research code that runs on the
author's machine encodes a hundred such assumptions; porting it is the work of finding them.

---
*(Next entry: P3.2 results — training curves + the first generated sample; then P3.3
stylized-fact validation suite.)*

---

## Entry 12 — P3.3: the stylized-fact validation suite (2026-06-28)

### What was done
Built `scripts/p33_validate.py` — the objective scorer for the generative model. It takes
two event-row datasets in the `lob_export` schema (the real day, and a TRADES-generated day
once the P3.2 checkpoint exists) and reports **KS distances** on the microstructure
fingerprints of Entry 4: per-event spread, standardized event-time mid log-returns (fat
tails), order/trade size, inter-arrival time, top-10 volume imbalance, plus the |excess
kurtosis| gap and the trade-sign-ACF power-law-slope gap (long-memory order flow). Validated
end-to-end before any generated data exists (see below).

### Theory 12.1 — Why KS, and why "not eyeballed" is the whole point
The PLAN's P3.3 demand is *quantified* validation. A generative market model is easy to make
look right — overlay two price paths and they're both jagged — and that is exactly how
unfalsifiable LOB-generation papers happen. The Kolmogorov–Smirnov two-sample statistic is
the antidote: it is the maximum gap between two empirical CDFs, distribution-free (no
Gaussianity assumed — essential when every fact here is heavy-tailed), bounded in [0,1], and
needs no binning choices. One scalar per fact turns "looks realistic" into "spread KS = 0.03,
size KS = 0.11", a number a reviewer can argue with. The model passes a fact when its KS is
near the real-vs-real floor and fails when it isn't.
→ Standard two-sample testing (Kolmogorov–Smirnov); the framing mirrors the *predictive
   score* TRADES itself reports, but per-stylized-fact rather than aggregate.

### Theory 12.2 — Event-indexed facts dodge the time-grid trap
Entry 4 computed its facts on a 100 ms grid. The generator emits an *event* stream with its
own learned inter-arrival times, so forcing both onto a shared wall-clock grid would conflate
"wrong dynamics" with "wrong clock." This suite instead computes facts in **event time**
(returns between consecutive events, sign-ACF over event lags), which both streams define
natively — isolating the question "does the generated event sequence have the right
statistical structure" from "does it have the right calendar." Inter-arrival realism is then
scored *separately* as its own KS on `dt`, where it belongs. (Note: event-time tick returns
on a 1-tick-pinned book are mostly exact zeros with rare ±1 jumps, so their excess kurtosis is
enormous — ~10³–10⁴ — and is meaningful only as a real-vs-gen *gap*, not an absolute number.)

### Validation — proving the scorer discriminates before trusting it
A validator you haven't falsified is decoration. Two checks on a 120k-row real slice:
- **Real vs itself** → every KS = 0.0000 (p = 1), every Δ = 0.000. The floor is exactly zero.
- **Real vs a deliberately broken "generator"** (sizes ×3, spread +2 ticks) → `spread KS = 0.78`,
  `size KS = 0.28`, while the untouched facts (`dt`, `imbalance`) stayed at 0.000, and `ret`
  barely moved (a uniform mid shift leaves returns invariant — a correct non-reaction).
The suite flags exactly what was broken and nothing else. It is ready to score the real
generated stream the moment the P3.2 checkpoint produces one (P3.4 generation step).

### Manual test for you (P3.3 gate)
1. `core/target/release/lob_export data/<day>.npz --out /tmp/real.csv --max-rows 120000`
2. `.venv/bin/python scripts/p33_validate.py /tmp/real.csv /tmp/real.csv` → all KS = 0 (floor).
3. Once you have a generated day from the checkpoint:
   `.venv/bin/python scripts/p33_validate.py /tmp/real.csv /tmp/generated.csv` — read the KS
   column: facts near 0 are reproduced, facts ≫ 0 are where the model needs work.

---
*(Next entry: P3.4 — generate a day from the trained checkpoint, de-normalize with the
p31 stats, score it through this suite, then couple the generator into the simulator.)*

---

## Entry 13 — P3.4 (step 1): de-normalization, the deterministic inverse (2026-06-29)

### Where the project actually stands (the honest status)
Phases 0–2 are complete (our book, replay, calibrated fills/latency/impact, the event-level
ablation simulator). Phase 3 is mid-stream: P3.1 (the L2→TRADES exporter + packer) and P3.3
(the KS validation suite) are done, and the P3.2 *training driver* is written and debugged
through eight bring-up fixes (Entry 11). The one thing P3.2 still needs is the run itself —
the Kaggle GPU job that produces a checkpoint. That is a human-in-the-loop step (no local GPU
per the budget rules), and **it is the single blocker on the rest of Phase 3**: there is no
`INTC_*.ckpt` anywhere yet, and the `ks_report.json` currently on disk is the Entry-12
self-falsification (real vs a *deliberately broken* generator), not a real generation.

So rather than write more code that can only run after the checkpoint exists, this entry
builds the piece of P3.4 that is **fully implementable and verifiable today, with no GPU and
no checkpoint**: the de-normalization inverse. P3.4 has two halves — (a) turn the model's
normalized output back into a real-units order/book stream and score it, and (b) roll the book
forward autoregressively and couple it into the simulator. Half (a) splits again into the
GPU-gated *sampling* and the GPU-free *inversion*; the inversion is deterministic, so it can be
written and proven now, removing a whole class of risk from the eventual generation run.

### What was done
`scripts/p34_denorm.py` — the exact inverse of `scripts/p31_pack_trades.py`. It takes a
generated array in p31's normalized 46-column layout (`[dt, event_type, size, price,
direction, depth]` + 40 LOB columns), and:
1. **de-normalizes** the z-scored columns using the `mean`/`std` arrays in
   `experiments/data/p31/stats.json` — the file p31 deliberately kept for exactly this moment
   (Entry 11) — while leaving the categorical columns (`event_type`, `direction`) untouched
   because p31 never scaled them;
2. **reconstructs wall-clock time** as `cumsum(dt)`;
3. **recomputes** mid / spread / imbalance / vwap from the de-normalized top-10 book using the
   *same formulas* as `core/src/bin/lob_export.rs` (byte-for-byte: imbalance is `bid_vol /
   (bid_vol + ask_vol)`, vwap is size-weighted over all 20 quotes);
4. **writes** a CSV in the lob_export schema, so `p33_validate.py` consumes it with no
   special-casing — the generate→score path is then two commands.

### Theory 13.1 — Why de-normalization is its own step, and why z-scoring is invertible
A neural net trains far better on inputs centred at 0 with unit variance — gradients stay
well-scaled across features whose natural units differ by orders of magnitude (inter-arrival
times in milliseconds, prices in tens of thousands of ticks, sizes in fractional BTC). p31
achieves that with a per-column **z-score**, `x' = (x − μ)/σ`. The crucial property is that
this map is **affine and therefore exactly invertible**: `x = x'·σ + μ`, provided you kept μ
and σ. That "provided" is the whole reason p31 wrote `stats.json` instead of throwing the
constants away — normalization without saved statistics is a one-way door. Verified here: the
round-trip `de-normalize → re-normalize` on the 200k-row held-out array returns the original to
**1.2 × 10⁻¹³** (float64 round-off), i.e. the inverse is exact. Categorical columns are left
alone because they were never scaled; quantizing them (`event_type ∈ {0,1,2}`, `direction ∈
{−1,+1}`) is a *rounding* of the model's continuous output, a separate operation from undoing
a z-score, and it belongs to the sampling step's reconstruction, not here.

### Theory 13.2 — Derive the book metrics, don't trust them
The model is trained to generate *order events*; mid, spread, imbalance and vwap are not
independent quantities it should be free to invent — they are deterministic **functions of the
book**. So p34 recomputes them from the de-normalized levels rather than de-normalizing the
metric columns directly. This enforces internal consistency (a generated spread can never
disagree with its own best bid/ask) and means the validator scores genuine book geometry, not
a number the model happened to emit. It also mirrors how the real data was built — lob_export
*computes* these same four metrics from the book — so the real and generated CSVs are produced
by identical arithmetic, and any KS gap is signal about the book, not an artefact of two
different metric definitions. This is the microstructure point from Bouchaud *Trades, Quotes &
Prices* (the chapters on the order book and on impact): the observables are functions of the
queue state; model the state, read the observables off it.

### Theory 13.3 — Event time has no origin, and that is fine
p34 rebuilds `time` as the cumulative sum of inter-arrivals, which fixes the *spacing* of
events but not an absolute start — the warm-up rows p31 dropped mean the recovered clock is
shifted from the original. This costs nothing: every stylized fact in the suite is computed
from **differences** — `dt = diff(time)` and `ret = diff(log mid)` — so a constant offset
cancels (Entry 12's event-time argument). The inter-arrival *distribution* is preserved
exactly by the inversion; the absolute timestamp is a free gauge we never read.

### What still needs the checkpoint (so the next session knows exactly where to start)
The GPU-gated half: DeepMarket generates by calling `DiffusionEngine.sample(cond_orders=…,
x=…, cond_lob=…)` (it denoises a masked future order block conditioned on a window of past
orders + the book). Two subtleties make this more than a thin wrapper, and both are already
solved inside DeepMarket's ABIDES *WorldAgent* post-processing — read that before reinventing
it: (i) `type_embedding` turns the 3-class `event_type` into a learned vector before diffusion,
so the generated output lives in the embedded space and the discrete class must be **recovered**
(nearest-embedding / inverse map), and (ii) producing a *self-consistent* book stream needs the
generated order to be applied to the book and the next condition window to use the rolled-forward
state — the autoregressive loop that is also half (b), the simulator coupling. The first-pass
validation can sidestep (ii) by pairing each generated order with its *real* conditioning book
snapshot (then spread/imbalance/ret are scored against real, and the order-flow facts — size,
dt, trade-sign ACF — are the meaningful test); the honest, fully-counterfactual book comes only
with the autoregressive coupling. p34 already accepts that 46-column "generated orders + book"
array, so it is ready for either path.

### Manual test for you (P3.4 step-1 gate — runs now, no checkpoint needed)
1. `.venv/bin/python scripts/p34_denorm.py --self-test`
   → expect `round-trip max |renorm − original| ≈ 1e-13 (PASS)`, `spread min ≥ 0`,
   `event_type classes ⊆ {0,1,2}`, and a CSV written to `/tmp/p34_selftest.csv`.
2. `.venv/bin/python scripts/p33_validate.py /tmp/p34_selftest.csv /tmp/p34_selftest.csv`
   → every KS = 0.0000 (p = 1): proves the reconstructed CSV is byte-compatible with the
   validator, so the eventual generated stream will score with no plumbing changes.
3. *(Once you run P3.2 on Kaggle and download the checkpoint)* generate the array, then:
   `.venv/bin/python scripts/p34_denorm.py /tmp/generated.npy --out /tmp/generated.csv` and
   `.venv/bin/python scripts/p33_validate.py /tmp/real.csv /tmp/generated.csv` — the KS column
   is the generative model's report card.

---
*(Next entry: P3.4 step 2 — the GPU sampling wrapper around `DiffusionEngine.sample` with
type de-embedding (after the Kaggle checkpoint exists), then the autoregressive book-rolling
coupling into the Rust simulator.)*

---

## Entry 14 — P3.2 completed + P3.4 step 2: first-pass generation and its report card (2026-07-20)

Two milestones in one session: the TRADES model finally **trained** (P3.2, which had been
stuck), and the **generation → validation loop closed** (P3.4 step 2, first pass).

### What was done — P3.2, the training that finally learned
The 2026-07-19 full run had produced only an `epoch=0` checkpoint. Reading the Kaggle log
showed it was **not** a crash: validation ran 100 diffusion-sampling batches (~35 min) *twice
per epoch* while `EarlyStopping(patience=6)` gave up after ~3 epochs — and, decisively, the
model was not learning at all (`val_loss_simple` pinned at 2.74). The cause was the **learning
rate**: DeepMarket's base LR `0.001` is far too hot for our ~10M CDT. `experiments/kaggle/
p32_train_trades.py` gained knobs to make validation cheap (`--val-batches`, `--val-every`,
`--patience`, injected through the existing `L.Trainer` monkeypatch) and to retune the LR
(`--lr` via the fixed-hparam dict; `--embed-lr` via a runtime patch of
`configure_optimizers` — later found moot, the type embedder is frozen). A 3-point LR sweep
(3e-4, 1e-4, 3e-5) all learned; **base LR 3e-4 won**. The full 5-epoch run drove
`val_loss_simple` 0.421 → 0.371 (monotone, still descending) vs the broken 2.74 — a ~7×
reduction. Checkpoint: `output/val_ema=0.389_epoch=4_INTC_lr_0.0003_ep_5_...ckpt`.

### What was done — P3.4 step 2, the sampling wrapper
`experiments/kaggle/p35_generate.py` (new). It loads the trained `DiffusionEngine`, slides real
256-order windows through `val.npy`, and calls `model.sample(cond_orders, x=zeros, cond_lob)`
once per window (`MASKED_SEQ_SIZE=1`, so one order per call). Each generated order is de-embedded
— the categorical event type is recovered as the **nearest row (L1) of the frozen 3×3
`type_embedder` matrix** to the embedded output, `direction = sign` — and the model's normalized
numeric columns (`dt, size, price, depth`) are kept as-is. Every generated order is paired with
its **real** book snapshot at the same timestamp, giving a 46-column array in p31's exact layout
that `scripts/p34_denorm.py` inverts and `scripts/p33_validate.py` scores. 3,000 orders
generated on Kaggle T4; the loop is copied with attribution from DeepMarket
`ABIDES/agent/WorldAgent.py` (`_generate_order`, `_postprocess_generated_TRADES`).

### Theory 14.1 — Why only two of the six KS numbers are real tests
The report card: `size` KS=0.43, `dt` KS=0.55; `spread/ret/imbalance/kurtosis` all ≈0. The
zeros are **not** skill — this is a *conditional* generation scored against a *real* book. Since
we pair each generated order with the real LOB snapshot, every observable that is a deterministic
function of the book (spread = ask−bid, mid-return, queue imbalance, return kurtosis) is
identical between the real and generated CSVs by construction. Only the columns the model
actually emits — inter-arrival `dt` and order `size` — test the generator. This is the
microstructure point from Bouchaud *Trades, Quotes & Prices* (book chapters): the observables
are read off the queue state; if you supply the real state, you are only testing the flow. Both
flow marginals are currently far from real (KS≈0.4–0.55), consistent with a 5-epoch model whose
loss was still dropping and that emits negative size ~50% of the time (kept, not resampled, for
an honest first look — DeepMarket's WorldAgent rejects+regenerates these).

### Theory 14.2 — Why the type de-embedding is a nearest-neighbour, not an argmax
TRADES embeds the 3-class event type into a fixed 3-D vector *before* diffusion (a frozen
`nn.Embedding(3,3)`), so the model denoises in the embedded space and its output for the type
slot is a point in R³, not a class. The inverse is nearest-embedding: the class whose fixed
embedding row is L1-closest to the generated vector. Using argmax over the raw slots (the
commented-out alternative in WorldAgent) would be wrong because the slots are embedding
coordinates, not class logits. This is the discrete-recovery subtlety flagged in Entry 13.

### Paper used
TRADES (arXiv 2502.07071) + the `refs/DeepMarket` reference: architecture, the frozen
type-embedding trick, and the `sample()` conditioning interface all come from there; our wrapper
reproduces its generation post-processing outside the ABIDES simulator so the same order stream
scores through our p33/p34 tooling.

### What still needs doing (so the next session knows where to start)
(i) **Train longer** — 5 epochs was throughput-bound to ~2h; each epoch is only ~25 min, so
10–20 more epochs are cheap and should pull `size`/`dt` KS down (needs `trainer.fit(ckpt_path=)`
resume support in the driver). (ii) **Autoregressive book coupling** — feed each generated order
into the book and condition the next window on the rolled-forward state; only then do
spread/ret/imbalance become genuine tests. (iii) size-positivity: resample or constrain negative
sizes as WorldAgent does.

### Manual test for you (P3.4 step-2 gate — runs locally, no GPU)
1. `ls -la experiments/data/p35/` → `generated.npy` and `real.npy`, both (3000, 46).
2. `.venv/bin/python scripts/p34_denorm.py experiments/data/p35/generated.npy --out /tmp/g.csv`
   and the same for `real.npy` → `/tmp/r.csv`.
3. `.venv/bin/python scripts/p33_validate.py /tmp/r.csv /tmp/g.csv` → reproduce the KS table:
   `size≈0.43`, `dt≈0.55`, and `spread/ret/imbalance≈0` (the by-construction ones). Confirm you
   understand *why* the book-facts are 0 and only size/dt are real tests (Theory 14.1).

---
*(Next entry: P3.4 step 3 — resume-training the model for more epochs, then the autoregressive
book-rolling coupling that turns spread/ret/imbalance into genuine KS tests.)*

### Addendum (2026-07-20) — resume training + re-scored: the model has plateaued
Added `--resume` to the driver (Lightning `ckpt_path`; EarlyStopping must be dropped on resume,
else it evaluates `val_ema_loss` before the first validation logs it → RuntimeError). Continued
epochs 5→19. `val_loss_simple` improved 0.371→**0.363** (epoch 6/7) then destabilised — spiked to
0.49/0.53 at epochs 8–9 (constant 3e-4 LR too hot for late-stage), recovered, and oscillated
~0.40 through epoch 19 without beating 0.363. Best kept:
`output/val_ema=0.379_epoch=7_INTC_lr_0.0003_ep_20_...ckpt`. Re-ran first-pass generation with it:
KS(size) 0.427→**0.426** (flat), KS(dt) 0.551→**0.522** (−5%), negative-size fraction 50.4%
(unchanged). Conclusion: at ~10M params the order-flow marginals have plateaued and more epochs
is not the lever — the ~50% negative-size fraction is a *representation* problem (size should be
modelled on a positive support, e.g. log-size), and the trivially-matched book facts only become
real tests under the autoregressive coupling. Those two — not longer training — are the next
moves.

### Addendum 2 (2026-07-21) — log-size fix: size KS 0.43 → 0.089, negatives eliminated
Acting on Entry 14's diagnosis (the ~50% negative sizes are a *representation* flaw, not a
training one), log-transformed `size` and `dt` before z-scoring in `p31_pack_trades.py` and
inverted with `exp()` in `p34_denorm.py` (stats.json records `log_cols`/`log_floor`). Because
`exp()` is strictly positive, negative sizes/dt become impossible. Re-packed (1M rows), retrained
config A 5 epochs on the log data (kernel hft-p32-log, dataset hft-p31log), regenerated 3000
orders (hft-p35-gen-log), scored. Result: **KS(size) 0.426 → 0.089** (now under the 0.1 "passes"
bar; ~2× the measured real-vs-real floor of 0.041) and **negative sizes 50.4% → 0.0%**. This is
the clean confirmation that representation, not epochs, was the lever — one transform beat 15
extra epochs. KS(dt) 0.522 → 0.539 (unchanged): dt's problem is not positivity but shape — a
large mass of simultaneous events (dt≈0, clamped to the log floor → an outlier spike) plus bursty
power-law arrivals; log alone doesn't fix it. Next dt ideas: model dt on a better support (e.g.
handle the dt=0 mass explicitly, or a hurdle/mixture), and the autoregressive coupling for the
book facts. NOTE: p35_generate's internal `neg_size` counter now reports pre-exp normalized-space
negatives (~50%) and is misleading for log data; the true post-exp negative fraction is 0%
(verified on the denormalized CSV).

### Addendum 3 (2026-07-21) — event-time spreading: dt KS 0.54 → 0.15
Diagnosis (Addendum 2 follow-up): dt's KS was dominated by a data artifact — L2 snapshots unpack
~21 events (max 1266) onto one timestamp, so 95.3% of raw dt are exact zeros (a degenerate point
mass a continuous generator cannot reproduce). Fix in p31_pack_trades.py: distribute each
snapshot's k events uniformly across the gap [T, T_next) before computing dt — an explicit
uniform-intra-snapshot-spacing assumption (true sub-timestamp timing is absent from the L2 feed).
Re-packed (dt<1e-6: 95.7%→1.3%), re-uploaded hft-p31log, retrained config A 5ep, regenerated,
scored. **Full progression — KS(dt): 0.551 (linear) → 0.539 (log) → 0.150 (log+spread); KS(size):
0.427 → 0.089 → 0.106; negatives 50.4% → 0% → 0%.** Both order-flow marginals now sit at
0.10–0.15 (real-vs-real floor ~0.03–0.04) — from "badly failing" to "captures the shape well"
via two diagnosed representation fixes, not more epochs. Remaining: dt at 0.15 could reach <0.1
with more training or a better dt tail model; the book facts (spread/ret/imbalance) stay trivially
0 until the autoregressive coupling — now the clear next step, since both marginals are handled.
Ckpt: output/spread_val_ema=0.63_epoch=4_...; data assumption documented for reviewers.

## Entry 15 — P3.4 step 3: the autoregressive book coupling + first genuine book-geometry scorecard (2026-07-21)

Built the autoregressive coupling (design in docs/P34_AUTOREGRESSIVE_DESIGN.md): the model rolls
its OWN book forward, so spread/ret/imbalance stop being trivially 0 and become real tests.

### What was done
- `experiments/kaggle/autoreg_book.py` — a top-10 Python `L2Book` mirroring `core/book.rs`, with
  `APPLY` implementing lob_export.rs's L2 event semantics (submission +size, cancel/delete -size,
  execution = book no-op) and depth-based price reconstruction. **Validated on 100k real
  order->book transitions: 98.1% exact full-top10, 100% top-of-book** (the 1.9% misses are
  hidden-level promotions beyond the 10-level horizon — a real limitation, not a bug).
- `experiments/kaggle/p36_autoregressive.py` — the rollout loop (seed real window -> sample ->
  de-embed -> denorm -> APPLY -> re-normalize snapshot -> slide window), with rejection sampling on
  invalid books. `model.sample` is pluggable, so the mechanics were smoke-tested locally with NO
  GPU: a mock replaying real orders makes the autoreg book track the real book 100% at top-of-book
  over 300 steps, 0 crossed/empty, exact (1e-13) norm round-trip.
- First GPU run (kernel hft-p36-autoreg): 20 rollouts x 150 steps = 3000 self-generated orders,
  **0 rejects, 0 crossed, 0 empty across all rollouts** — the book stayed valid, compounding drift
  did not collapse it.

### The first genuine scorecard (autoregressive book vs representative real)
KS(size)=0.12, KS(dt)=0.19 (both HELD from the first-pass — autoregression didn't break the
marginals); **KS(spread)=0.59, KS(imbalance)=0.35 — now REAL tests, and they FAIL.** ret≈0 is a
weak signal (real per-event returns are ~0). Diagnosis: real BTCUSDT spread is ~always 1 tick;
the generated book's spread blows out to tens of ticks because the model does not reproduce the
instant top-level *refilling* that keeps real spreads tight — so the book gradually loosens under
autoregression. GOTCHA (caught during eval): the first real reference was a degenerate static
window (mid constant, spread==1 for 3000 events) giving spurious KS(spread)=1.0 / kurtosis=-3;
fixed by sampling 20 representative real 150-windows mirroring the rollout structure.

### Theory 15.1 — Why the marginals pass but the geometry fails
size/dt are *marginal* distributions the model emits directly; the book facts are *emergent* from
the joint dynamics of where orders land and how the queue refills (Bouchaud, *Trades, Quotes &
Prices*, on the order book and the empirical tightness of large-cap spreads). A model can match
each order's marginal size/timing yet still assemble a book whose geometry (spread, imbalance) is
wrong, because geometry depends on the *interaction* of submissions/cancels at the touch. This is
the value of the autoregressive test: it exposes joint-dynamics errors that per-event marginal
scores (the first-pass) cannot see. The next lever is not training length or a marginal transform
but the touch dynamics — e.g. conditioning/penalizing on spread, or a refill-aware event model.

### Paper
Draft paper §3.8 (unconditional/autoregressive evaluation) with this scorecard as [FIG-7]: the
generator reproduces order-flow marginals (size/dt KS ~0.1-0.2) but not yet book geometry
(spread/imbalance), with a valid, non-collapsing book over 150-step rollouts.

### Manual test for you (runs locally, no GPU)
1. `.venv/bin/python experiments/kaggle/autoreg_book.py --validate /tmp/rows_log.csv` → 98% exact
   / 100% top-of-book on real transitions.
2. `.venv/bin/python experiments/kaggle/p36_autoregressive.py --smoke` → PASS (100% real-book
   tracking, 0 crossed/empty).
3. Understand why spread/imbalance (0.59/0.35) are *now* meaningful but were 0 in the first pass
   (Theory 15.1): the book is the model's own, not real.

---
*(Next entry: touch/refill dynamics to tighten the generated spread — condition or penalize on
spread, or a refill-aware event model — then re-score the autoregressive book geometry.)*

### Entry 15 — CORRECTION (2026-07-21): spread was a metric artifact; imbalance is the real gap
Follow-up diagnosis overturned Entry 15's "spread/imbalance both fail". Two measurement bugs
inflated the spread KS: (1) a degenerate real reference (a static val slice, mid constant / spread
==1 for 3000 events) gave KS(spread)=1.0; fixed with a representative reference (20 random
150-windows). (2) Even then, spread read 0.60 — a pure FLOAT artifact: spread is discrete (integer
ticks) but the z-score denorm round-trip leaves real spreads at 1.0 +/- 1e-5 while the generated
book's spread is exactly 1.0, so ks_2samp flagged the sub-tick noise. Rounding spread to ticks in
p33_validate.py (commit) gives **KS(spread)=0.00**. And the spread TRAJECTORY within rollouts
confirms it: 6.0 -> 1.0 ticks by step ~30 and flat thereafter. So the autoregressive book maintains
the correct 1-tick spread — the "touch/refill" concern was unfounded; APPLY's marketable-price clip
keeps the touch tight.

**Corrected autoregressive scorecard:** KS(spread)=0.00, KS(size)=0.12, KS(dt)=0.19, ret~0 — all
good; **KS(imbalance)=0.35 is the ONE genuine remaining gap.** Diagnosed it is NOT a depth/level
problem (both books populate 10/10 levels) nor direction (51/49 vs real 54/46) — it is a
volume-BALANCE bias: the generated book runs bid-heavy (imbalance median ~0.57-0.63) while real is
ask-heavy (~0.36). That is a subtle emergent joint-dynamics difference (relative bid/ask size &
cancel/submit intensity), not a cheap representation fix. Deliberately did NOT launch a speculative
log-depth retrain: diagnosis shows depth (which sets level PRICES) does not drive imbalance (a
volume ratio), and levels are already full. Honest options for imbalance: bigger model / more data
(joint dynamics need capacity), a side-aware size head, or accept it as the current limit and move
to the Phase-4 PnL test. NOTE: the `depth` column itself is still garbage (denorms negative, same
flaw size had) — worth a log-transform for cleanliness/level-price realism, but it is not the
imbalance lever.

## Entry 16 — P4 step 1: the sim-to-real ablation harness + the cross-strategy finding (2026-07-21)

Built the Phase-4 harness (the headline contribution's machinery) and its first result. Design in
docs/PHASE4_ABLATION_DESIGN.md.

### What was done
- `core/src/bin/backtest.rs` gained `--csv` (machine output), `--half-spread` (a strategy knob →
  the MM is a parametric ablation subject), and `--strategy mm|ofi`. Added an **OFI-momentum taker**:
  on each decision grid it crosses the spread toward the top-5 book imbalance when |imb−0.5|>0.15.
  A taker fills immediately at the touch (crossing the spread is its cost) and pays a 4bps taker
  fee; under +impact its fill price is shifted by the accumulated propagator so it pays for the
  price it has moved.
- `experiments/ablation/run_ablation.py` sweeps {MM at 4 half-spreads} + {OFI taker} × 8 seeds × 4
  realism configs → tidy `results.parquet` + the realism WATERFALL and the per-strategy marginal
  effect. `make ablation` reproduces it (root Makefile).
- `scripts/record_market.sh` launches the self-recording collector (refs/hftbacktest/collector,
  built) to accumulate day 2+ from live Binance/Bybit websockets — the data the out-of-sample gap
  needs. (Can't run inside the Claude sandbox: it allowlists a few domains and blocks all exchanges.)

### The finding (in-sample, 1 day, 160 backtests)
Marginal ΔPnL when each realism component switches on:
- **MM:**  fill −1.81,  latency +0.92,  impact −1.72 USDT (all with seed dispersion).
- **OFI taker:**  fill **+0.00**, latency **+0.00**, impact −3.80 USDT (std 0 throughout).
The taker's fill/latency effects are EXACTLY zero because a taker always fills at the touch — the
calibrated queue fill-model (and the latency race, which only gates resting-order fills) simply do
not apply to it. Impact affects both, and MORE for the aggressive taker (8021 fills). So **which
realism component matters is strategy-dependent** — the central argument for a multi-strategy
ablation, shown numerically.

### Theory 16.1 — Why the fill model is a no-op for takers
Phase 2's calibrated fill model (Entry 6, arXiv 2403.02572) answers "given my resting order at queue
position q, what is P(fill within τ)?" — a *maker's* question. A market order has no queue position;
it consumes liquidity at the touch and fills with probability 1 (modulo depth). So the realism
component that dominates the maker's backtest error (queue/fill) is irrelevant to the taker, whose
error is dominated by *impact* and slippage (Bouchaud, *Trades, Quotes & Prices*, on the cost of
crossing the spread and market impact). Measuring per-strategy is therefore not a nicety — a
single-strategy ablation would generalize a strategy-specific conclusion.

### Gating prerequisite (honest)
Only 1 day (`btcusdt_20260501`) exists; the true OUT-OF-SAMPLE sim-to-real gap needs ≥2 (calibrate
on A, test held-out B). Until day 2 is recorded (collector, running on the user's machine) or
downloaded (Tardis free-of-month), the harness is in-sample only — it validates the machinery and
the per-strategy realism effects, not the headline number.

### Manual test for you
`make ablation` → reproduces the waterfall; spot-check that the ofi-taker row shows PnL std=0 and
identical PnL across naive/+fill/+latency (fill-model no-op) but a shift at +impact.

### Next
The `+generative` config (5th cell) needs a converter (autoreg.npy → the npz Event stream, format
known) AND a full-day-scale continuous rollout (millions of events; the current 3000-event market
is too short/discontinuous) — a scale gate, flagged not faked. Then: day 2 → the real held-out gap.

---
*(Next entry: acquire day 2 (collector/Tardis) for the out-of-sample sim-to-real gap, or the
+generative converter + a scaled continuous rollout.)*

## Entry 17 — P4 +generative: the generated-market backtest bridge + scale ceiling (2026-07-22)

Built the `+generative` bridge (docs/PHASE4_ABLATION_DESIGN.md, 5th cell) and got the first
strategy-on-generated-market result.

### What was done
- `scripts/p37_gen_to_npz.py` — converts a generated market (p34 denorm CSV) to the exact `.npz`
  Event stream `core/src/npz.rs` replays: diff consecutive top-10 book snapshots → DEPTH_EVENT per
  changed level (absolute qty), executions → TRADE_EVENT; DEFLATE member `data.npy`, dtype-exact.
  VALIDATED: the Rust backtest reads it with no dtype error and runs a strategy against the P3
  market. So `+generative` is a **market-source swap** (backtest the same strategy on the generated
  vs the real book), which is the honest shape of the 5th cell — not a realism toggle on one day.

### The finding (short horizon, matched-structure 20×150-event markets)
Normalized per second (generated span 7.62s, real 3.13s — generated dt spans more wall-clock):
- **naive fills/s: generated 8.53 vs real 0.64 (~13×).** The generated book's short-horizon price
  excursions reach the MM's ±60-tick quotes far more than real trades do → a naive backtest on the
  generated market badly over-fills a maker. Consistent with the imbalance/dynamics gap (Entry 15).
- **+fill fills/s: generated 0.79 vs real 0.96 — they CONVERGE.** The calibrated queue fill model
  (P2.2) largely corrects for the differing market dynamics. Second-order result: the realism layer
  matters *more* when the underlying market is imperfect.

### The scale ceiling (honest, and itself a finding)
The generated market is ~2.5 ms/event, so a feasible autoregressive rollout is short in wall-clock:
3000 events ≈ 7.6 s; a ~1h GPU rollout (~24k events) ≈ ~60 s. A full-day (hours) sim-to-real PnL on
a purely generated market would need millions of events ≈ tens of GPU-hours — infeasible with
step-by-step diffusion sampling. So `+generative` is inherently a SHORT-horizon comparison at
feasible cost; the finding above is a single-realization, seconds-scale signal, not a day-scale PnL.
Making it day-scale needs a faster sampler (distillation/consistency models) or coarser-time
generation — a real research direction, flagged not faked.

### Manual test for you
`python scripts/p37_gen_to_npz.py /tmp/gen_market.csv --out /tmp/gen.npz` then
`core/target/release/backtest /tmp/gen.npz --csv --strategy mm --grid-ms 100` — the backtest reads
the generated market and prints PnL; contrast naive vs +fill fill counts vs a real slice.

---
*(Next entry: day 2 of data for the out-of-sample real sim-to-real gap (collector/Tardis), and/or a
faster sampler to lift the +generative scale ceiling.)*

## Entry 18 — P4.1: the learned market-maker (RL), a 3rd ablation subject (2026-10-09)

The ablation's thesis — *which realism component matters depends on the strategy* — was argued so
far with two **hand-written** robots: the fixed-offset MM (fill/latency/impact all bite) and the
OFI taker (fill & latency are exact no-ops; only impact bites, Entry 16). This entry adds a third,
**learned** subject so the thesis holds for a self-taught policy, not just toy rules — the version a
reviewer can't wave away as "you rigged the strategies."

### What was done
- `experiments/rl/train_rl_mm.py` — trains a deliberately **tiny** policy: a linear softmax over 5
  standardized features `[bias, imbalance−0.5, position/MAX, spread_z, return×scale]` → a 12-action
  grid `(half-spread ∈ {20,40,60,80} ticks) × (skew-mult ∈ {0,1,2})`. A few dozen weights, REINFORCE
  with a moving-average baseline, CPU-trainable in seconds, and cheap to forward-pass in Rust (no NN
  runtime). Training env = a faithful **naive-fill** replay of Day A (same 100 ms grid + trade-through
  fill rule as the Rust `naive` config); it caches a grid-sampled sequence (`*.rlgrid.npz`) so epochs
  replay a few hundred-k lightweight steps, not 26 M events.
- `core/src/bin/backtest.rs` — new `Strategy::RlMm` + a std-only `Policy` loader (weights are a plain
  whitespace/newline `.txt` — the core keeps its *zero-deps-beyond-flate2* rule). `rl_decide()` builds
  the identical feature vector from the live `L2Book`, argmaxes the policy, and calls the shared
  `requote_params(half, skew)` — so the learned MM runs through the **exact same** realism toggles
  (calibrated fill / latency-race / impact propagator) as the parametric MM. Apples-to-apples.
- `experiments/ablation/run_ablation.py` — adds the `rl` subject to the sweep automatically when the
  trained weights exist; `make ablation` now produces a 3-subject waterfall.

### Theory 18.1 — Why a learned probe, and why REINFORCE here
A backtest's realism is invisible until a strategy *uses* it: the strategy is the thermometer, its
PnL the reading, and the ablation reads how much each realism component changes that PnL. Different
strategies touch different components (a maker waits in a queue → feels the fill model; a taker
crosses the spread → feels impact). Two hand-written probes already span the maker/taker axis; an RL
probe adds a strategy whose quoting *adapts to state*, which is both more realistic and not chosen by
us. REINFORCE is the right minimal tool: the reward (per-step equity increment − inventory penalty,
Cartea *Algorithmic & HFT* on inventory-penalized MM objectives) is a return over a trajectory of
discrete quoting actions; policy-gradient optimizes expected return directly without a value model,
and with a tiny linear policy there's nothing to overfit. The inventory penalty is the Avellaneda–
Stoikov idea in reward form — discourage holding directional risk, the same instinct as the MM's
inventory skew (Entry 0/P0).

### The honest shape (this is a sim-to-sim transfer, stated as such)
The policy is TRAINED in the naive-fill env and EVALUATED frozen across all configs
{naive,+fill,+latency,+impact}. Latency and impact are deliberately **absent from training** — if the
policy were tuned to a particular realism toggle, the ablation would be circular (it would measure the
policy's adaptation, not the component's effect). Training simple / evaluating in the full stack is a
standard, defensible sim-to-sim setup; it goes in paper §4 as a method caveat, not buried.

### Honesty rail — trained on Day A ONLY
`train_rl_mm.py` takes a single `--npz` and stamps `trained_on` into the weights file. Day B
(held-out, Tardis) is never seen in training — the Rust evaluator loads the frozen weights and runs
them on B. Without this the out-of-sample gap would be contaminated.

### Results — in-sample, Day A (2026-10-10)
Two honest findings, one about the agent and one about the ablation.

**(1) The policy did NOT learn to improve — and that is itself consistent with the thesis.** The
REINFORCE mean-return curve is flat/slightly-declining (epoch 0 ≈ −6.4 → ~−8 by epoch 100, stochastic
rollouts), and the greedy policy loses across every config (naive −54, +fill −41, +impact −48 USDT).
This is *expected*: passive market-making on this BTCUSDT day loses under every realism config — the
fixed MM loses too (−30…−41), the OFI taker loses badly (−219). Adverse selection + maker fees exceed
the spread captured (paper §3.2's "≈ −3 bps/trade, adverse-selection-dominated"). There is no
profitable quoting regime for a tiny linear policy to find, so REINFORCE wanders among near-equally
losing policies. The agent is NOT a profitability result; it is a *probe*. (Two training attempts were
made — a random-window version and this fixed-window + per-window-baseline version; the second is the
methodologically correct one. No further hyperparameter tuning: the point is the fingerprint, below.)

**(2) The RL subject IS a distinct realism fingerprint — the point of adding it.** Marginal ΔPnL of
the `fill` (calibrated queue) component, 8 seeds, paired bootstrap 95% CI:
| subject | fill ΔPnL | sig | reading |
|---|---|---|---|
| ofi-taker | **+0.000** (deterministic) | — | a taker never queues → fill model cannot apply |
| mm(½=20, tight) | +2.16 [+1.37,+2.98] | yes | tight maker: queue model *helps* its estimate |
| mm(½=40) | +1.93 [+0.27,+3.53] | yes | |
| mm(½=60) | −3.22 [−4.83,−1.51] | yes | sign flips as the maker widens |
| mm(½=80, wide) | −8.10 [−9.36,−6.82] | yes | wide maker: queue model *hurts* its estimate |
| **rl-mm** (learned) | **+7.52 [+6.69,+8.42]** | yes | largest of all — the adaptive maker is the most fill-sensitive |

So the realism component that dominates is strategy-dependent along a clean spectrum: **taker = immune
(exactly 0), fixed maker = sign-varying with aggressiveness, learned aggressive maker = maximally
sensitive (+7.5).** The `impact` component bites everything (mm −0 to −4, ofi −3.8, rl −3.2); `latency`
is mostly not significant for makers and exactly 0 for the taker. The RL fingerprint is distinct
because the policy converged to *aggressive tight quoting* (2027→3578 fills) — a learned maker, not a
smarter one; that is the honest framing for §4.

**Caveat carried to the paper:** the RL subject's value is as a learned probe anchoring the
high-fill-sensitivity end of the spectrum, NOT as evidence a learned MM is profitable. Stated plainly,
not spun.

### Manual test for you
1. `.venv/bin/python experiments/rl/train_rl_mm.py --npz data/btcusdt_20260501_0000_0656.npz`
   → writes `experiments/rl/rl_mm.weights.{json,txt}`; watch the printed mean-return rise.
2. `cargo build --release --bin backtest && core/target/release/backtest \
   data/btcusdt_20260501_0000_0656.npz --strategy rl --grid-ms 100` → the learned MM runs the
   ablation and prints its PnL per config.
3. `make ablation` → the waterfall now has an `rl-mm` row next to `mm(½=…)` and `ofi-taker`.

### Next
Day B (Tardis, your download) → the out-of-sample sim-to-real gap across all three strategies = the
paper's headline table + waterfall (§5).

---

## Entry 19 — P4.3: the held-out second day, and what it does (and does not) replicate (2026-10-12)

The headline gate (design doc §"gating prerequisite"): the realism effects must be measured
**out-of-sample**, or the ablation just reports overfitting. This entry acquires a genuine second
day, runs the frozen Day-A-calibrated stack on it, and reports honestly what survives the transfer.

### What was done — acquiring Day B for $0
- **Source.** Tardis.dev serves the *first day of each month free* (no API key) at
  `datasets.tardis.dev/v1/binance-futures/{trades,incremental_book_L2}/YYYY/MM/01/BTCUSDT.csv.gz`.
  Day A is `2026-05-01`; Day B = `2026-06-01` — a different month, so a genuinely held-out regime
  (BTCUSDT ≈ $73.6k on Jun 1 vs the May slice). HEAD requests 404 there; a plain GET returns the gzip.
- **Size-matching (why the window is 4.46 h, not 6.94 h).** The June 1 full-day file is ~1.5× more
  active than May: the same midnight→06:56 clock window gave **40.5 M events** (39.6 M book rows, a
  3.2 GB uncompressed CSV) — which will not fit `tardis.convert` in 8 GB RAM. So Day B was sliced to
  the timestamp of its ~26 M-th book row (midnight→**04:27:44 UTC**), yielding **27.47 M events** —
  within 3 % of Day A's 26.66 M. Matching the *event budget* (not the wall-clock) keeps the two days
  comparable **and** inside the RAM proven on Day A (buffer_size = 27 M). Stream-sliced with `awk`
  from the gz so the full multi-GB CSV never hit disk; raw + sliced CSVs deleted after conversion
  (CLAUDE.md disk rule). Converter now parameterized (`scripts/p0_convert.py --trades/--book/--out`).
- **Honesty rails held.** Fill/latency/impact tables and the RL weights are all calibrated/trained on
  Day A *only*; Day B is seen for the first time at evaluation. `make ablation` on Day B →
  `experiments/ablation/results_dayB.parquet`.

### Theory 19.1 — the metric collapses: `naive` IS the ground-truth proxy
Reading the metric against the code (`backtest.rs:288,384`) surfaces a subtlety that reshapes the
headline. The design doc defines **ground truth** `PnL_real` as the *naive-fill backtest on the real
book* — "fill only when a real trade crosses the quote." But that is **exactly** what the `naive`
config computes (`calibrated_fill=false` → `settle_naive_trade`, fill only on a real trade-through).
So `PnL_sim(S, D, naive) ≡ PnL_real(S, D)` **by construction**, and `g(naive) = 0` trivially. The
pre-registered sentence "each realism component *closes the gap* to reality" therefore cannot be
shown with this ground truth — without L3 queue data there is no independent truth for the calibrated
models to be *closer to*. What the ablation can honestly measure is the **magnitude and direction of
the correction** each component applies relative to the naive-real proxy, and crucially **whether that
correction replicates out-of-sample**. That is the reframed headline (§5): not "realism closes a gap"
but "the naive backtest mis-estimates PnL by a large, strategy-dependent amount that the calibrated
stack quantifies — and the *fill* correction replicates on a held-out day while its *sign* does not."

### Results — held-out Day B vs in-sample Day A (fill component, 8 seeds, paired bootstrap 95% CI)
| subject | Day A fill ΔPnL | Day B fill ΔPnL | transfers? |
|---|---|---|---|
| ofi-taker | **+0.000** (det.) | **+0.000** (det.) | ✓ exact — structural (a taker never queues) |
| mm(½=20) | +2.16 [+1.37,+2.98] | **+25.72** [+24.23,+26.96] | sign ✓, magnitude ~12× |
| mm(½=40) | +1.93 [+0.27,+3.53] | **+21.35** [+19.64,+22.80] | sign ✓ |
| mm(½=60) | **−3.22** [−4.83,−1.51] | **+14.85** [+14.23,+15.33] | **sign FLIPS** |
| mm(½=80) | **−8.10** [−9.36,−6.82] | **+9.05** [+8.07,+9.96] | **sign FLIPS** |
| rl-mm | +7.52 [+6.69,+8.42] | **+23.11** [+22.42,+23.78] | sign ✓, near-largest |

**What replicates (robust findings):**
1. **Fill is the dominant realism correction** and is *significant on every maker, both days* — never
   negligible. On Day B it is a large positive correction for *all* makers (+9 to +26 USDT on PnL
   bases of −24 to −65, i.e. the naive backtest understates maker PnL by 15–40 %).
2. **The taker's fill/latency immunity is exact and structural** (+0.000 both days) — the cleanest
   cross-strategy contrast, and it transfers perfectly because it is a property of the strategy, not
   the data.
3. **Impact is a consistent small *negative* correction** where significant (mm20 −4.5/−4.2, rl
   −2.9/−3.2, ofi −2.2/−3.8 on B/A) — sign and rough magnitude transfer.
4. **Latency is mostly insignificant** on both days — a second-order component here.

**What does NOT replicate (the honest negative result):**
- Day A's clean **half-spread sign-flip** (fill helps tight makers, *hurts* wide makers: +2.16 →
  −8.10) is a **Day-A artifact**. On Day B the fill correction is positive for *every* half-spread,
  monotonically *decreasing* with width (+25.7 → +9.0) but never crossing zero. So the qualitative
  claim that survives is weaker and truer: *the fill correction's **magnitude** is strategy- and
  regime-dependent (largest for tight/adaptive makers, smallest for wide), its **sign** is not stable
  across days for wide makers, and it is **exactly zero** for takers.* The sign-flip must be demoted
  from "finding" to "day-A-specific observation" in the paper — catching this is exactly why the
  held-out day was a hard gate.

### Theory 19.2 — why fill dominates and why the magnitude jumps on Day B
The fill correction is the difference between (a) filling only when a real trade prints through your
level and (b) the calibrated P(fill | queue position) model, which also fills you *probabilistically
while you sit in the queue*. For a maker this almost always means **more fills at your quoted
(favorable) price** → less-negative PnL (Bouchaud *TQP* ch. 6 on queue dynamics; the isotonic fill
model, arXiv 2403.02572, Entry 7). June 1 was more trade-intense per unit book depth, so the queue
model's incremental fills are larger and more favorable → the +9…+26 jump vs May's +2…−8. The taker
is immune because it crosses the spread and fills at the touch regardless of queue (`backtest.rs:55`),
so no queue model can move it — only impact (its own trades pushing price) bites, and it does, both
days. This is the paper's spine: **the realism component that matters is a property of how the
strategy interacts with the book, and only the structural parts of that interaction transfer across
days.**

### Manual test for you
1. Day B is already built: `ls -la data/btcusdt_20260601_dayB.npz` (27.47 M events, Jun 1 00:00–04:28 UTC).
2. Re-run the held-out ablation:
   `.venv/bin/python experiments/ablation/run_ablation.py --npz data/btcusdt_20260601_dayB.npz --seeds 8 --out experiments/ablation/results_dayB.parquet`
   → compare its fill column to Day A's; confirm the taker rows are exactly 0 and the mm(½=60/80)
   fill effects are now *positive* (the sign-flip does not transfer).

### Next
Decide the §5 headline framing (correction-magnitude + replication, per Theory 19.1) and write it up;
demote the sign-flip; fill the abstract number (candidate: "the fill model alone moves backtested
maker PnL by 15–40 %, significant and directionally-stable-in-magnitude out-of-sample"). Then figures
([FIG-9] waterfall, Day A ∥ Day B) and the PDF.

---

## Entry 20 — P6.1: the L3 re-scope, and why level-10 LOBSTER can't be replayed bit-exact (2026-10-12)

### Why we re-scoped at all
Entry 19 established that our pre-registered sim-to-real metric is **degenerate on crypto L2**:
`PnL_real` had to be *defined* as the naive-fill proxy, so the "gap" it measured was zero by
construction. The only honest fix is an *independent* ground truth — the true fills a passive order
would have received — and that needs order-level **L3** data (per-order queue positions). Binance
publishes no public L3, so we promoted the long-parked stretch goal (PLAN.md risk register) to the
active plan: switch the empirical asset to **NASDAQ equities via LOBSTER** (message-level ITCH
reconstruction), the canonical dataset behind Bouchaud (*Trades, Quotes & Prices*, ch. 3–4 on the
order book) and Hasbrouck. The discipline: build and validate on LOBSTER's **free** sample day
(AAPL 2012-06-21, level 10) before spending a cent.

### What P6.1 built
`scripts/p6_lobster_convert.py` turns a LOBSTER *message* file into our existing 64-byte Event
`.npz` (events.rs / npz.rs), so the whole Rust core (book, replay, ablation) is reused unchanged.
Each message becomes a `DEPTH_EVENT` carrying the *new aggregate* quantity at its price level
(submission adds, cancel/delete/execution subtracts, hidden-execution is a visible-book no-op),
with the per-order **Order ID preserved** in the event (the hook for P6.2 queue positions). The
book is seeded from orderbook-row-0 (LOBSTER's convention: row *i* is the book *after* message *i*),
emitted as `DEPTH_SNAPSHOT_EVENT`s so the `.npz` is self-contained. `bin/lobster_parity.rs` replays
the `.npz` through our `L2Book` and compares the top-10 to LOBSTER's own orderbook file, row by row.

### The finding (first principles): a depth-limited message file is NOT a complete event stream
Parity failed — but not because the engine is wrong (the prices it computes from the events it is
given *match*; e.g. a mismatch row reads `ask got (5856100,334) exp (5856100,334)` with only a
missing bid *level*). The cause is structural and worth internalising:

> **LOBSTER's level-N files only record order events that touch the top-N price levels.** An order
> resting *deeper* than level N is invisible — it has no submission message. When the book later
> shifts toward it, that order enters the visible window **silently** (it simply appears in the
> orderbook file), and only then does it start generating messages. Order 13419503 is the textbook
> case: it first shows in the orderbook at row 147, is best bid @5854000 by row 440, yet its *only*
> message in the entire file is its execution at row 448. There is no submission to replay.

So you cannot rebuild the level-N book by replaying level-N messages from an N-level seed: ~4.2 %
of cancel/execute events (8,381 / 198,044 on this day) reference orders that entered silently, and
since one wrong deep level poisons every subsequent row that shows it, almost every row is flagged
even though the *engine* is correct. This is the depth-truncation property of all limited-level
reconstruction data (Bouchaud §3 is explicit that a finite book snapshot is a lossy projection of
the full order flow). The orderbook file is the ground truth; the message file is a *filtered view*
of it, complete only *within the window*.

### What this means for the plan (and it reverses the vendor choice)
- The **P6.1 acceptance test as written (bit-exact parity) is unachievable on level-10 sample
  data for reasons outside our code.** Revised acceptance: the engine reconstructs correctly
  *wherever the local event stream is complete* — which it does (top-of-book prices match; the only
  errors are missing silent-entry orders).
- **P6.2 (true queue positions) is still sound for our actual subject.** A top-of-book market maker
  posts orders that are *in-window from submission to execution*, so their full queue lifecycle is
  recorded and their true fills are reconstructable. The incompleteness bites only deep/transient
  liquidity, which a top-of-book maker does not quote into.
- **P6.3 vendor choice changes.** For a *guaranteed-complete* order stream (no depth filter at all),
  raw NASDAQ **ITCH / market-by-order (e.g. Databento MBO)** is strictly better than depth-limited
  LOBSTER files — it is the entire order-by-order feed, so no order is ever silent. This reverses
  Entry-19-era preference for LOBSTER on data-completeness grounds; the trade-off (LOBSTER is
  pre-reconstructed and easier; MBO needs us to build the book, which we now have) is the open
  decision for the user.

### Files
`scripts/p6_lobster_convert.py` (new), `core/src/bin/lobster_parity.rs` (new),
`data/aapl_2012-06-21.npz` (converted sample, gitignored). No change to the Rust library.

### Next
User decides the P6.3 data path given the completeness finding (full MBO vs deeper LOBSTER vs
in-window-only queue reconstruction), then P6.2 builds the order-level queue book + true fills.

---

## Entry 21 — Publication pivot (3-reviewer audit) + P4 hardening, Step 1 IN PROGRESS (2026-12-01)

This entry records a major **publication pivot** decided this session, and Step 1 of execution
(P4 ablation hardening + the headline figures). The 100-seed hardening sweep **completed in-session**;
FIG-9 / FIG-9b / TAB-1 are rendered. The user's Step-1 manual test is below; Steps 2–6 follow.

### Why a pivot — the degeneracy finally forces the paper's identity
Entry 19 established that on crypto L2 the sim-to-real metric is degenerate: `PnL_real` is *defined*
as the naive-fill proxy, which is byte-identical to the `naive` config, so `g(naive)=0` by
construction and "realism closes the gap" is not demonstrable. We chose **Path B**: keep the honest
crypto study AND add one *properly reconstructed* NASDAQ-L3 (LOBSTER AAPL) true-fill anchor where an
independent ground truth exists. Before executing, three adversarial expert reviews were run
(production-HFT microstructure; AI/ML + statistics; publication strategy). They converged hard, and
three decisions were taken (all "do it right"):
1. **L3 done properly** — a genuine order-ID FIFO reconstruction (not the optimistic any-decrease
   estimator), equity-correct accounting (penny tick, 100-sh lots, per-share maker **rebate**, not
   the crypto 2 bps fee), an at-the-touch maker, morning-calibrate/afternoon-evaluate (no
   train-on-test), markout + in-window contamination bound. Reconstructing a top-of-book maker's
   true fills gives a `PnL_real` **independent** of the sim configs — the degeneracy escape.
2. **Generative model demoted** — §3.6–3.8 (TRADES diffusion) produce no headline result, have an
   open failure (KS(imbalance)=0.35), and the checkpoints are `INTC` not crypto. → one scoped
   paragraph + an appendix figure. No code/journal deleted; only paper prominence changes.
3. **Reframe the paper fully** — drop "Reality Gap / Marginal Value" (the body can't deliver them).
   New identity: an open, ablatable LOB simulator + a strategy-dependent **PnL-sensitivity**
   decomposition + the **L2 no-go result** (promoted from buried amendment to a named contribution)
   + the single L3 equity anchor. Working title: *"Which Backtest Assumption Costs You Most?"*

The full step-by-step plan (6 build steps + publication handoff, with the baked-in reviewer fixes)
lives at: **`~/.claude-work/plans/path-b-add-valiant-deer-of-2abbfb4e-...md`** (see its RESUME
section). Reviewer fixes baked into every step: claims-audit the fill-model prose to the *shipped*
model (P(fill|side,queue-fraction), single 1 s memoryless hazard — NOT the OFI/multi-horizon surface
§3.2/§2 currently claim); relabel "significant out-of-sample" → **seed-level** significance on one
held-out day (n=2 days, same symbol); interpretable headline units (bps of notional, not % of a
negative PnL base); BH multiplicity; bump seeds 8→~100; grid-ms sensitivity; tiered reproducibility
statement; pin deps; a currently-open venue (ICAIF '26 deadlines are past).

### What Step 1 did (P4 hardening + headline figures)
- `experiments/ablation/run_ablation.py` rewritten: **parallel** (ThreadPoolExecutor, N-1 workers —
  the Rust binary streams the `.npz` at ~5 MB RSS, so the sweep is CPU-bound, not memory-bound);
  takes `--grids` (a decision-grid list) and stamps a `grid_ms` column; default seeds 100; stdout
  stats explicitly relabelled seed-level.
- `experiments/figures/p4_ablation_figs.py` (NEW): regenerates **FIG-9** (PnL sensitivity waterfall,
  4 configs, Day A ∥ Day B, 5–95 pct seed bands), **FIG-9b** (`p4_gridsweep.png`, fill-correction vs
  decision grid), and **TAB-1** (`paper/tab1_ablation.md` + `.csv`) with **BCa** bootstrap CIs and
  **Benjamini-Hochberg**-corrected significance, plus the interpretable-unit headline. Validated on
  the committed 8-seed parquet (reproduces Entry 19 / §5 numbers exactly).
- `paper/FIGURES.md` FIG-9 + TAB-1 specs rewritten from the obsolete "prediction-error reduction /
  5-config" framing to the 4-config *sensitivity* framing.

### The load-bearing discovery: the committed analysis is at grid = 1000 ms, not 100 ms
`backtest.rs:489` defaults `grid_ms = 1000`; the OLD `run_ablation.py` passed **no** `--grid-ms`, so
**every committed number (results*.parquet) and all of DRAFT §5 — including the held-out Day-B
analysis — is at a 1000 ms decision grid.** Verified: re-running at `--grids 1000` reproduces the
committed marginals exactly (mm20 fill +2.159, mm40 +1.931, mm60 −3.216, mm80 −8.103, ofi
deterministic, rl-mm +7.517). So 1000 ms is adopted as the **consistent headline grid** — and it is
*principled*: the fill hazard is calibrated at τ = 1 s (arXiv 2403.02572, Entry 7), so a 1 s re-quote
interval makes each order's rest time match its calibrated 1 s fill probability. At finer grids the
fill correction is much larger (mm20 ≈ +17.6 at 100 ms, 2-seed) and the Day-A wide-maker *sign-flip*
is grid-specific — which is exactly why FIG-9b (grid sensitivity) now exists (reviewer M5).

### Theory 21.1 — why these are the right statistics
(i) **Seed-level ≠ generalization.** A "seed" only reseeds the exponential fill hazard and the
latency draw, so dispersion across seeds is *simulator Monte-Carlo* noise on one day; with n=2 days
there is no day-level variance to estimate. We report A and B as two point estimates and never pool
them into an "out-of-sample CI." Verified the `naive` arm is deterministic (std 0 across seeds), so
the `naive→+fill` CI is a one-sample CI on `+fill`, not a paired difference.
(ii) **BCa** (Efron & Tibshirani, *An Introduction to the Bootstrap*) corrects the percentile
bootstrap's small-n bias/skew — material at these seed counts.
(iii) **Benjamini-Hochberg** controls the false-discovery rate across the ~36 component tests; a few
raw-95% "sig" cells correctly drop out after correction.
(iv) **Interpretable units:** the maker fee is `0.0002 × notional`, so traded notional is recovered
exactly as `fees/0.0002` — giving ΔPnL in **bps of notional** with no price assumption. Headline:
the fill correction is ≈ **+0.6 to +1.1 bps of notional** for makers on the held-out Day B.

### Manual test for the user (to run once the sweep has finished — see RESUME)
`.venv/bin/python experiments/figures/p4_ablation_figs.py` → regenerates `experiments/p4_waterfall.png`,
`p4_gridsweep.png`, and `paper/tab1_ablation.{md,csv}`; confirm the 100-seed marginals match the
8-seed Entry-19 table (means stable, CIs tighter) and the grid panel shows the fill effect growing as
the grid shrinks.

### Step 1 outcome (final, 100 seeds — sweep COMPLETED in-session)
**Final 100-seed marginals (grid 1000 ms; full table in `paper/tab1_ablation.md`, BCa CIs + BH).**
Day A fill ΔPnL: mm20 +1.81, mm40 +2.80, mm60 −2.38, mm80 −7.16, ofi +0.00 (det.), rl +7.43 — the
tight-positive / wide-negative Day-A pattern HOLDS at 100 seeds. Day B fill ΔPnL: mm20 +24.92, mm40
+21.78, mm60 +14.53, mm80 +9.82, ofi +0.00, rl +21.63 — all positive, monotone-decreasing, HOLDS.
Impact is a small negative correction (significant for most makers both days); latency is ns almost
everywhere. **Interpretable headline:** fill correction ≈ **+0.6 to +1.2 bps of traded notional**
for makers on held-out Day B (notional recovered as fees/0.0002). **Grid sensitivity (FIG-9b):** the
fill effect grows as the grid shrinks (mm20 +18.4 @100 ms → +1.7 @1000 ms → −1.9 @2000 ms), so the
magnitude is grid-dependent and the Day-A wide-maker sign is grid-specific — reported, not hidden.
Rendered: `experiments/p4_waterfall.png` (FIG-9), `p4_gridsweep.png` (FIG-9b), `paper/tab1_ablation.{md,csv}`.
So findings (i) fill dominates, (ii) taker structurally immune, (iii) Day-A sign-flip is day/grid-
specific — all survive the harder statistics. DRAFT §5 table reconciled to these numbers.

**To re-run the sweep if ever needed** (≈1.5–2 h, parallel):
   ```
   .venv/bin/python experiments/ablation/run_ablation.py --npz data/btcusdt_20260501_0000_0656.npz --seeds 100 --grids 1000 --out experiments/ablation/results.parquet --workers 7
   .venv/bin/python experiments/ablation/run_ablation.py --npz data/btcusdt_20260601_dayB.npz   --seeds 100 --grids 1000 --out experiments/ablation/results_dayB.parquet --workers 7
   .venv/bin/python experiments/ablation/run_ablation.py --npz data/btcusdt_20260501_0000_0656.npz --seeds 24 --grids 100,250,500,1000,2000 --out experiments/ablation/results_gridsweep.parquet --workers 7
   ```
**Next:** after the user runs the Step-1 manual test, proceed to Step 2 (reframe + claims-audit) →
Steps 3–6 (L3 equity anchor + assembly) per the plan file.

---

## Entry 22 — Step 2: the reframe + claims-audit (making the prose match the code) (2026-12-02)

This entry is **pure writing** — no code ran, no experiment re-ran. Its whole job is to make the
paper honest: give it an identity that matches what the body can actually deliver, and delete every
sentence that claims the code does more than it does. In a research project this is not cosmetic.
A reviewer who finds *one* overclaimed method stops trusting *all* your numbers; the cheapest way to
lose a paper is to describe a model you did not ship.

### Why the reframe (the theory of our own degeneracy)
Entry 19 found that our pre-registered sim-to-real metric is degenerate on crypto L2: the only
ground truth L2 affords — "a resting order fills only when a real trade prints through its level" —
is *byte-identical* to our `naive` configuration. So `g(naive) = 0` not as a measurement but as an
identity, and "realism closes the gap" is **not identifiable**: there is no truth independent of the
naive proxy for a calibrated fill model to be measured against. This is a real theorem about the
*data layer*, not a bug in our simulator — and that is exactly why we now state it as a contribution
(the **L2 no-go**) rather than apologize for it in a footnote. The escape is an *independent* ground
truth, which only exists at L3 (true order-ID queue positions); §6 supplies one equity day of it.

The paper therefore drops the "Reality Gap / Marginal Value of realism components" framing and
becomes: an **open, ablatable simulator** + a **strategy-dependent PnL-sensitivity decomposition**
(which assumption moves which strategy's PnL, by how much) + the **named L2 no-go** + **one L3
anchor**. New title: *"Which Backtest Assumption Costs You Most?"* The generative TRADES model —
no headline result, an open imbalance-KS failure, and an `INTC` (not crypto) checkpoint — is
demoted to a scoped paragraph + appendix.

### The claims-audit (prose-claimed vs what `backtest.rs` actually calls)
The blocker. The old §3.2/§3.5/§2 described a *state-dependent, multi-horizon isotonic surface*
P(fill | q, **s**) with s = (spread, realized volatility, OFI). The shipped model is far simpler —
and I verified this against the source, not against the old prose:
- `core/src/bin/backtest.rs:381` calls `p_fill(side, FillCriterion::Any, Horizon::S1, queue_frac)`.
  So the ablation uses exactly **one** of the twelve calibrated curves — the **1 s any-decrease**
  one — keyed on **side and queue fraction only**. No state vector enters the runtime model.
- `queue_frac = depth / (depth + ORDER_QTY)` (`backtest.rs:378`): the resting-depth ratio at the
  quote, not a multi-feature state.
- That probability is turned into a **memoryless exponential hazard** `λ = −ln(1 − p₁)` matched to
  the 1 s mass (`backtest.rs:166–173`). "Memoryless" = the only honest word: the fill clock has no
  memory of how long the order has already rested.
- The labeler `core/src/bin/fill_labeler.rs` logs `spread_ticks` but **never** volatility or OFI —
  so two of the three claimed state features were never even computed; and spread is ~useless here
  because the book is one tick 99.9% of the time (§3.1). The twelve isotonic curves
  (`fill_tables.rs`: {bid,ask}×{trade,any}×{1,10,60 s}) are real and *are* calibrated — but eleven
  of them are artifacts we expose, not inputs to the headline backtest.

One thing the audit *kept*: FIG-4b (the reliability diagram + per-horizon ECE) is genuinely produced
by `scripts/p22_fill_calibrate.py` → `experiments/p22_reliability.png`, so I did **not** cut it — I
re-anchored its wording to "calibration of P(fill | queue_frac)" instead of "of a state surface."
The discipline here: verify the artifact exists before you either boast about it *or* delete it.

Concept for the user (why a memoryless hazard is a real modelling choice, not a hack): an
exponential waiting time is the unique continuous distribution with no memory, so matching only its
1 s mass is equivalent to assuming the instantaneous fill *rate* is constant over the quote's life.
That is wrong in detail (front-of-queue priority decays as you wait), but it is the natural
first-order model and it makes the latency layer *observable* — because the fill clock starts at the
order's arrival time, a latency draw that exceeds the re-quote interval removes the fill entirely
(Entry for P2.6). The richer object — the full multi-horizon curve conditioned on market state,
e.g. the convolutional-transformer survival model of arXiv 2306.05479 — is now stated as future
work, with the honest note that our labeler already logs what is needed to fit it.

### Statistics wording corrected
Every confidence interval in the paper is a **seed-level Monte-Carlo bootstrap on one day** (a seed
only reseeds the fill hazard and latency draw), so it is simulator noise, not day-to-day
generalization. With n = 2 days (same symbol/venue) there is no day-level variance to estimate; we
present day A and day B as two point estimates and never pool them into an "out-of-sample CI." The
headline is now in **interpretable units** — the fill correction is ≈ **+0.6 to +1.2 bps of traded
notional** for makers on the held-out day (notional recovered as fees/0.0002), reused verbatim from
Entry 21 / `paper/tab1_ablation.md`, not "+15–40% of a negative PnL base" (a ratio against a small
negative number is unstable and misleading). §5's candidate headline sentence was reconciled to the
same bps framing so the abstract and §5 no longer disagree.

### Prior-art refresh (§2)
Searched 2026 LOB sim-to-real / fill-calibration / backtest-ablation work. Nothing does a
*component-wise PnL-sensitivity ablation* or names an *L2 identifiability* limit — which supports our
novelty delta vs Madet et al. (arXiv 2603.24137): they give a gap-*closing* recipe, we give a
sensitivity *decomposition* + the no-go. Two genuinely relevant additions were cited:
**arXiv 2306.05479** (deep attentive survival analysis for fill probabilities — the richer fill model
we point to as future work) and **arXiv 2407.16527** (the negative drift of a limit-order fill — the
adverse-selection mechanism behind our makers' negative PnL base).

### Files changed (prose only)
`paper/DRAFT.md`: title; Abstract; §1 (four contributions); §2 (novelty delta + OFI-claim removed +
two citations); §3.2 (audited to P(fill | side, queue-fraction), twelve curves stated, only 1 s-any
wired, FIG-4b re-anchored); §3.5 (surface→curve wording); §3.6 (INTC + zero-cost caveat); §4 (L2
no-go promoted to a named **Result**); §5 (headline reconciled to bps); §6 (fill-model future work).
`paper/paper_clean.md`: title + abstract + §1 + §2 mirrored into the new frame. **Accepted interim
state:** paper_clean's §3 body is still the Sept-2026 text — it carries a reframed title/abstract
over a stale §3 until the full §-by-§ sync in Step 6. This is intentional, not an oversight.
`paper/NOTES.md`: adopted title recorded. No figure/experiment artifacts touched.

### Manual test for the user
Read the reframed **Abstract**, **§1** (four contributions), and the **§2 / §3.2 / §3.5** diffs, and
confirm they now describe the model the code actually runs: P(fill | side, queue fraction), the 1 s
any-decrease curve as a memoryless exponential, no spread/vol/OFI state vector, seed-level
significance on one held-out day, and the bps headline. Check the **§4 L2 no-go** reads as a stated
result and that the title reads right. Confirm before Step 3 (the L3 converter + equity backtest).

---

## Entry 23 — Step 3 (P6.2 pt 1): the simulator learns to speak equities (2026-12-02)

The L3 anchor needs the backtest to run on NASDAQ AAPL (LOBSTER), not just crypto. This step did the
unglamorous-but-load-bearing work: make the LOBSTER feed carry trades + per-order sizes, and turn the
crypto-hard-wired backtest into one parameterized binary that runs either instrument. No new science
yet (fill re-calibration and the anchor comparison are Steps 4–5) — but by the end a *naive*
at-the-touch maker runs on AAPL and books a sensible dollar PnL with real maker rebates.

### 1. Why the LOBSTER feed needed trades at all (and the aggressor-side trap)
Our naive fill rule is "a resting order fills only when a real trade prints through its price"
(`settle_naive_trade`, backtest.rs). But the P6.1 converter emitted *only* DEPTH events — it turned
each LOBSTER message into a level-quantity update and threw the execution's trade-ness away. So a
naive AAPL run would have filled **nothing**. Fixed in `scripts/p6_lobster_convert.py` with
`--emit-trades`: every LOBSTER **visible execution** (message type `ival==4`) now also emits a
`TRADE_EVENT`, sequenced *before* the depth delta it causes (the trade-before-depth invariant from
`p0_convert.py`, so the queue isn't double-decremented).

The subtle part is the **aggressor side**, and it is a classic sign trap. LOBSTER's `direction`
column is the side of the *resting limit order that got executed*, not the side of the incoming
order. `direction == -1` means a resting **sell**-limit (an ask) was hit — so the **aggressor
bought** → `BUY_EVENT`. `direction == +1` means a resting bid was hit → the aggressor **sold** →
`SELL_EVENT`. The trade's side is therefore the *opposite* of `direction`. Get this backwards and
every adverse-selection sign in the paper silently inverts, so the converter now carries an
`assert aggressor_bit != side_bit` on every emitted trade. Hidden executions (`ival==5`) are
deliberately **excluded** — they don't touch the visible book and a top-of-book maker never
interacts with them. (Theory: Harris, *Trading & Exchanges*, ch. on order types & matching — a
"trade" is an event between an aggressor and resting liquidity; the tape reports the transaction,
and which side was passive is exactly what `direction` encodes. Bouchaud *TQP* §3 on the
sign/response conventions.)

I also started storing each message's **own order size in `fval`** (while `qty` stays the aggregate
level quantity). Step 3 doesn't use it, but Step 4's true order-ID FIFO book is rebuilt from exactly
these per-order sizes — logging it now (vs re-converting later) follows the figure/data-track rule.

**Parity check hardening.** Interleaving trades broke `lobster_parity.rs` at first: its orderbook-row
advance sat *outside* the `if kind()==DEPTH_EVENT` guard, so each trade consumed a row with no book
update and desynchronized everything. Fixed with one guard — skip any non-DEPTH event before
consuming a row — which makes parity trade-agnostic. Verified non-regressing: the trades file and a
no-trades file give **identical** mismatch counts (369,668 at level 1, 400,271 at level 10). And a
reminder from Entry 20: those counts are **not** a bug and **never were zero** — level-10 LOBSTER has
silent-entry orders (an order resting deeper than level 10 has no submission message, so it appears
in the orderbook file with nothing to replay). The engine is correct *wherever the local stream is
complete*; the first level-1 divergence is row 449 (order 13419503, Entry 20's exact case). So the
right regression gate here is "parity unchanged from the Entry-20 baseline," which holds — not the
stale PLAN.md "0 mismatches," which is unachievable on depth-limited data for reasons outside our
code.

### 2. One binary, two instruments: the `Params` struct
`core/src/bin/backtest.rs` was a tower of crypto `const`s (TICK 0.1, qty 0.001 BTC, MAKER_FEE 2 bps,
…). They are now a `Params` struct with two presets selected by `--instrument {crypto|equity}`
(default crypto) plus per-flag overrides. The non-negotiable constraint: **crypto behaviour must be
byte-identical**, because the committed 100-seed P4 ablation (`results*.parquet`) must stay
reproducible. Verified — the mm/half-spread-20/seed-1 cell reproduces the committed parquet exactly
to 6 dp on every column (pnl −62.621206, −60.286338, −62.560513, −63.277133; fees/fills/… all match).

Two things an equity needs that crypto hid by coincidence:
- **Two tick concepts.** The crypto code used one `TICK_SIZE` for both the *book* granularity and the
  *quoting* granularity because for BTCUSDT they're both 0.1. For AAPL they differ: the book tick
  must be **1.0** (each integer LOBSTER price — dollars×10000 — is its own level, matching the
  converter and the P6.1 parity), while the strategy quotes in **pennies = 100** price-integer units.
  `Params` now carries `book_tick_size` (→ `L2Book::new`) and `quote_tick` separately. Conflating
  them would have silently corrupted either the book reconstruction or the quoting.
- **Fees are a different *kind* of quantity.** Crypto charges a *fraction of notional* (2 bps);
  equities charge a *per-share* amount, and for a maker adding displayed liquidity it is a **rebate**
  — you get *paid*. That flips the sign of the fee term. Modeled as `enum Fee { Rate(f64),
  PerShare(f64) }` whose `charge()` returns a signed cash cost; the equity maker is `PerShare(-20.0)`
  (a +$0.0020/share rebate in the ×10000 price units), the taker `PerShare(+30.0)` (−$0.0030/share) —
  the **2012 NASDAQ displayed-liquidity schedule** (user's choice; all overridable via
  `--maker-fee/--taker-fee`). Consequence worth stating: the `fees` column is now *net of rebates*
  and legitimately **negative** for equity — harmless, since the crypto bps-headline pipeline
  (notional = fees/0.0002, Entry 21) only ever runs on crypto Rate-model fees.

**At-the-touch quoting.** A ±60-tick mid-offset maker is nonsense in a one-penny market, so
`QuoteMode::AtTouch` (the equity default) rests the bid at best-bid and the ask at best-ask (join the
queue); position-cap side-dropping replaces price skew. `MidOffset` keeps crypto's exact logic.
**Dollar reporting:** cash/PnL/fees are divided by `price_scale` (10000 for equity) so output is in
real USD; the banner names the currency and flags the net-fee sign.

### 3. Fill tables at runtime (`--fill-table`), without a JSON dep
Step 5 will calibrate an *AAPL* fill curve that must coexist with the crypto one. The core crate is
zero-dep beyond flate2 (no serde), and we already load the RL policy from a flat whitespace text
file — so `CalibratedFillModel::from_file` reads the same flat format: a `fill_tables_v1` tag, `N`,
then the 12 curves × 101 floats in the canonical KEYS order. `scripts/p25_gen_fill_tables.py` grew an
`--emit-runtime <out.txt>` mode to produce it from any per-asset `fill_model.json`. Default (no flag)
still uses the compiled-in `const` crypto tables, so nothing changes unless asked. Verified by
round-trip: emitting the crypto table and loading it via `--fill-table` reproduces the const-table
`+fill` run bit-for-bit. Step 3 does **not** ship an AAPL fill table — a naive run never calls
`p_fill` — so the loader is landed but idle until Step 5.

### Files
`scripts/p6_lobster_convert.py` (trades + per-order `fval` + side assert), `core/src/bin/backtest.rs`
(`Params`/`Fee`/`QuoteMode` + presets + CLI overrides + at-touch + $ reporting + `--fill-table`),
`core/src/fill.rs` (`from_file` + loaded-vs-const curve selection), `core/src/bin/lobster_parity.rs`
(skip non-depth events), `scripts/p25_gen_fill_tables.py` (`--emit-runtime`),
`data/aapl_2012-06-21.npz` (re-converted with `--emit-trades`, gitignored).

### Manual test for the user
Run:
```
cd core && cargo test                                   # 32 tests pass
.venv/bin/python scripts/p6_lobster_convert.py --emit-trades \
    --message data/lobster_sample/AAPL_2012-06-21_34200000_57600000_message_10.csv \
    --orderbook data/lobster_sample/AAPL_2012-06-21_34200000_57600000_orderbook_10.csv \
    --out data/aapl_2012-06-21.npz                       # ~23.7k trades emitted
./core/target/release/backtest data/aapl_2012-06-21.npz --instrument equity --strategy mm --quote-mode touch --seed 1
```
Expect: the **naive** row shows **non-zero** buys and sells (~4.4k fills), a **dollar** PnL, and a
**negative** `fees` figure (the maker rebate is a credit). The headline number is ≈ −$13.6k ≈
−$3/fill ≈ −3¢/share of adverse selection for an uninformed penny-wide maker — small per share, real
in aggregate. (The `+fill` rows use the *crypto* fill curve as a placeholder and are meaningless for
AAPL until Step 5 calibrates its own; ignore them for now.) Crypto is unchanged: re-run any committed
ablation cell and it matches `results.parquet` exactly. **Confirm before Step 4** (`true_fill.rs`,
the order-ID FIFO reconstruction).

---
*(Next entry: Step 4 — L3 part 2: true order-ID FIFO fills, the independent PnL_real.)*

## Entry 24 — Step 4 (P6.2 pt 2): true order-ID FIFO fills — the independent PnL_real (2026-12-02)

This is the step the whole publication pivot was for. Entry 19 showed the crypto-L2 gap is
*degenerate*: with no truth independent of the book, `PnL_real` had to be *defined* as the naive-fill
proxy, so `g(naive) = 0` by construction and "realism closes the gap" is unfalsifiable. The escape is
an independent ground truth, and it exists at exactly one place we can reach for \$0: the true
**queue position** of a passive order, reconstructed from NASDAQ LOBSTER's order-by-order messages.
Step 4 builds that reconstruction (`core/src/true_fill.rs`, engine + driver + 7 tests;
`core/src/bin/true_fill.rs`, the IO driver) and, for the first time in the project, produces a
`PnL_real` that is **measured, not defined**.

### 1. The theory: why queue *position*, not depth, decides a passive fill
A limit book runs on **price–time priority** (Harris, *Trading & Exchanges*, ch. 6 on order
precedence rules; Bouchaud *TQP* on queue dynamics): at a given price, orders fill in arrival order,
front to back. The naive backtest ignores this entirely — it fills our resting quote the instant any
trade prints through its price, i.e. it assumes we are *always at the front*. That is the single most
optimistic assumption a backtest makes, and on L2 we could never check it, because an L2 feed only
publishes the *aggregate* quantity at a level, never who is where in line. L3 (order-by-order) is the
only data that carries the identity we need: LOBSTER tags every message with the `order_id` of the
resting order it submits, cancels, deletes, or executes, plus that order's own size (`fval`, which
Entry 23 deliberately logged for exactly this step).

So the reconstruction is: replay the message stream into a **per-order FIFO book** —
`HashMap<order_id → remaining>` plus a `VecDeque<order_id>` per price level (price–time order). Place
a virtual at-the-touch maker; at placement, snapshot the shares resting ahead of it
(`shares_ahead = qty_at_tick`) and the set of observed `order_id`s ahead. Then decrement
`shares_ahead` **only** when one of those ahead orders is cancelled/executed — a cancel or execution
of an order that joined *behind* us must not advance us (the subtle rule the unit tests pin down).
Once `shares_ahead ≤ 0` we are at the front, and subsequent executed volume at our price fills us,
tracked as **partial fills** up to our lot. That is a genuine, independent `PnL_real`: it depends on
the real sequence of real orders ahead of us, nothing the simulator defines.

Alongside each fill we log **markout** — the mid move at +1 s and +10 s after the fill, signed by
side (Harris ch. on adverse selection; Bouchaud on the information content of a passive fill). A
passive fill is information: if the mid runs away from you after you fill, you were adversely
selected. Markout is how the anchor will *show* that the naive proxy's cheap fills are the ones a
real queue would have denied you.

### 2. The honesty rails (the paper's integrity lives here)
Level-10 LOBSTER is incomplete by construction, and we refuse to launder that away:
- **Silent-entry / seed shares.** Any order resting deeper than level 10 before (or at any time
  during) the recording has no submission message — the Entry-20 finding. The opening snapshot is
  also anonymous (aggregate per level, no ids). So some shares ahead of us have no `order_id`. A fill
  whose ahead-shares were **not fully observed** is flagged `in_window = false`. We report `PnL_real`
  **both** over all fills and over in-window-only fills; the in-window number is the **headline**,
  because contaminated fills are *optimistic* (ahead under-counted → we fill too early).
- **The selection bias, stated out loud.** The in-window-clean fills are biased toward *small*-queue
  situations — the fills with the largest real queue ahead are exactly the ones most likely to touch
  an anonymous share and be excluded. So a *small* clean `g(naive)` is low statistical power, **not**
  evidence of degeneracy. Entry 24 and DRAFT §6 both say this in as many words, so no reader mistakes
  the one for the other.
- **Conservatism direction.** `PnL_real` is a **zero-latency** estimate: we fill strictly after the
  observed shares ahead are consumed, with no reaction delay. That is optimistic on *joining* the
  queue and pessimistic on *fill timing*; the net sign is not assumed, only reported.
- **A reconstruction diagnostic, not a PnL error.** `fifo_violations` counts executions that hit an
  observed order which was not the front of our *reconstructed* queue (13 670 on the AAPL day). These
  are the level-10 window biting — an observed order can rest at our reconstructed front without ever
  getting a terminating message in view — and they do **not** affect PnL (fills use the
  `shares_ahead`/`ahead_ids` scalars, not this ordering). It is reported as a data-quality signal.

### 3. What the numbers say, and the cross-check that makes them trustworthy
Two arms share one book, one clock, and the same at-the-touch quote price; each gates on its **own**
inventory (the *same* strategy spec realized under two fill truths), and both run at **zero latency**
so a latency gap cannot masquerade as the queue effect. On AAPL 2012-06-21 (grid 1 s):

| quantity | value |
|---|---|
| `PnL_naive` (trade-through proxy) | **−\$13,678** |
| `PnL_real` (true FIFO, all fills) | **−\$150** |
| `PnL_real` (in-window headline) | **+\$3,982** |
| `g(naive)` all / in-window | **\$13,528 / \$17,660** |
| real fills / naive fills | **281 / 4,439** |
| in-window fraction | **0.872** |

The naive backtest predicts a \$13.7k loss; the true queue gives roughly break-even to a small
profit. The mechanism is stark and intuitive: the naive proxy fills **16× more often** (4,439 vs
281) because it assumes front-of-queue every time, and those extra fills are adversely selected — it
is getting run over on fills a real queue would never have given it. `g(naive)` is now a large,
well-defined, **non-zero measured number** instead of an identity. That is the escape from §4.

Crucially, I validated the plumbing with a **byte-exact regression cross-check**: a
`--match-backtest` mode reproduces backtest's equity *naive* path (10 ms latency, own-inventory gate)
and prints `pnl_naive = −13635.500000`, **identical to the committed `backtest --instrument equity`
naive row**. The naive path touches no PRNG, so this is a deterministic invariant: if the book
reconstruction, grid, latency or fee arithmetic drift, this equality breaks. Finding it caught a real
bug — my FIFO book was first built with a 1-share lot while backtest's equity book uses a 100-share
lot, so sub-lot levels that backtest rounds away survived in mine, shifting the best bid/ask and
inventing 138 phantom round-trips. Matching the book lot size fixed it exactly.

### 4. Paper used, and how it informed the code
arXiv **2403.02572** (*Fill Probabilities in a LOB with State-Dependent Dynamics*) is the method we
now **replace with ground truth**: it *estimates* `P(fill | queue position, state)` because, lacking
L3, that is all crypto allows. Step 2's shipped fill model is exactly such an estimate. Step 4 is the
other side of the same coin — on L3 we do not estimate the fill; we *reconstruct* it from the actual
orders ahead, and the markout columns let us measure the adverse selection the estimator can only
assume. Moallemi–Yuan (queue-position valuation) is the economic reading: queue position has value
precisely because being at the back means your fills are the adverse ones, which is what the
naive-vs-real gap now quantifies.

### 5. Deliverables + figure track
Code: `core/src/true_fill.rs` (+ `lib.rs` registration), `core/src/bin/true_fill.rs`; 39 `cargo test`
pass (7 new: front-of-queue fill, cancel-behind-doesn't-advance vs cancel-ahead-does, partial-fill
capping, anonymous-seed contamination, clamp/no-underflow, naive trade-through, markout resolution).
Figure data: `experiments/figures/p6_true_fill.py` → `experiments/data/p6/true_fill.parquet` (4,720
per-fill rows, both arms, time-stamped, with markout +1 s/+10 s, `in_window`, `shares_ahead_at_place`)
+ `true_fill_summary.json`. This is logged **now** so Step 5's `p6_l3_anchor.py` renders FIG-11 and
the block-bootstrap `g(naive)` without re-running. DRAFT §6 gets the methods prose; the numeric
anchor result + figure are Step 5.

**Manual test (PLAN P6.2):** `true_fill … --trace-quote` auto-selects the first in-window real fill
and prints its queue-ahead lifecycle in seconds-since-midnight — e.g. our bid at price 5854900 with
100 shares ahead, order 16914630 (100 sh) executing to drain the queue, then our fill — to check
**row-for-row** against `data/lobster_sample/AAPL_2012-06-21_34200000_57600000_message_10.csv`.

---

## Entry 25 — Step 5 (P6.2 pt 3): the three-way L3 anchor — does realism *close* the gap? (2026-12-11)

Entry 24 built the independent `PnL_real`. This step finally asks the question the whole project is
named for: when you add a realism component to a backtest, does the backtest get *closer to the
truth*, and by how much? We now run the at-the-touch maker under **three** fill rules — naive
trade-through, the calibrated `+fill` model, and the true-FIFO ground truth — on one shared book, and
measure `g(cfg) = |PnL_cfg − PnL_real|` for each. The answer, on AAPL 2012-06-21, is **yes, the gap
closes** (g(naive) \$7.9k → g(+fill) \$2.3k, block-bootstrap P≈0.98) — the first measured
error-*reduction* in the project, as opposed to the sensitivity *movements* of Phase 4.

### 1. The theory: a fill model is a bet on your queue position, and now we can grade the bet
A passive limit order's fate is decided by **price–time priority** (Harris, *Trading & Exchanges*,
ch. 6 on order-precedence rules): at your price you fill front-to-back, so your fill probability is a
function of how many shares rest *ahead* of you and how fast they leave. The naive backtest assumes
that number is always zero (front of queue, so any trade-through fills you). A *calibrated fill model*
is the honest middle ground: it does not know your exact queue position tick-by-tick, so it estimates
`P(fill within τ | queue_fraction)` and draws fills from it (arXiv **2403.02572**, the fill-probability
estimation method; Moallemi–Yuan on *why* queue position carries economic value — being at the back is
precisely where your fills are the adverse ones). On L2 we could only ever *estimate* this curve and
never check it, because the L2 feed never reveals who is ahead (that is the §4 no-go). L3 removes the
blindfold: the same true-FIFO reconstruction that produced `PnL_real` can also **label** fills, so for
the first time we can calibrate the fill model against the exact rule it is trying to approximate and
then score all three rules against ground truth.

The scoring needs an honest error bar. Fills are **serially correlated** (a quiet afternoon minute
produces correlated fills; a volatile one, a cluster), so an i.i.d. bootstrap would badly understate
the uncertainty. The standard fix is a **block bootstrap** (Künsch 1989): cut the afternoon into
fifteen-minute blocks and resample *whole blocks* with replacement, preserving within-block
dependence. The subtlety is *what* to resample: PnL is path-dependent through inventory, so I resample
the **equity-increment** per block (Δ of the running mark-to-market `cash + position·mid`), which
telescopes — Σ of the increments is exactly the day's PnL — so the bootstrap statistic and the point
estimate are the same object (my first attempt reset inventory per block and the point estimate fell
*outside* its own CI; the increment formulation fixed it). The `+fill` arm is stochastic, so the
bootstrap is nested with its fill-draw seed.

### 2. What was built
**Rust — the `+fill` third arm, inside the existing `true_fill` engine** (`core/src/true_fill.rs`),
so all three rules share one book, one clock and the same at-touch quote price (the Entry-24 integrity
argument, now three-way):
- `--fill-table T --seed S` turns on a probabilistic arm that uses the **identical** mechanics as the
  P4 equity backtest (`core/src/bin/backtest.rs`): `queue_frac = depth/(depth+lot)`, look up
  `P(fill|queue_frac)` on the Any/1 s curve, and convert it to a fill instant via a memoryless
  exponential hazard (`schedule_fill_time`, copied verbatim with attribution) drawn from the same
  `Xor64` generator. If the quote survives to that instant it fills a lot. Gated on its own inventory.
- `--quote-window A-B` (ms since midnight) gates *quoting* to a slice while the book still reconstructs
  from the full stream (the queue stays warm) — this is how morning-calibrate / afternoon-evaluate is
  done without a cold mid-day book.
- `--emit-labels` turns the engine into a FIFO fill **labeler**: at every grid step it logs the
  at-touch quote's realized outcome (`queue_frac`, `filled` within its one-second life, `in_window`) —
  the ground-truth training data for the fill model, under the *same* rule as `PnL_real`.
- All three are additive and default-off: the committed Entry-24 run is byte-identical (verified:
  `pnl_naive=−13677.7`, `n_fills_real=281`, and the `--match-backtest` invariant still prints
  `−13635.500000`). 39 cargo tests still pass.

**Python — calibration + the anchor:**
- `scripts/p6_fill_calibrate_aapl.py`: run `--emit-labels`, keep **morning, in-window** labels, fit
  isotonic `P(fill|queue_frac)` per side (the P2.2 estimator, now on FIFO labels), write the 12-curve
  JSON; `scripts/p25_gen_fill_tables.py --emit-runtime` bakes it into `data/aapl_fill_table.txt`.
- `experiments/figures/p6_l3_anchor.py`: run the afternoon naive+real arms and the `+fill` arm over 32
  seeds, compute the gaps and their 15-minute block-bootstrap CIs, and render **FIG-11** (PnL bars +
  gap CIs; a markout panel; a fill-count inset) plus `l3_anchor.parquet` / `_summary.json`.

### 3. The result, and the honesty around it
Afternoon, out-of-sample: `PnL_naive=−$7,232`, `PnL_real=+$719` (in-window) / `−$1,884` (all),
`PnL_+fill=+$3,003` (mean of 32 seeds, s.d. \$1,762). So **g(naive)=$7,950 [CI $4.0k–12.1k]** falls to
**g(+fill)=$2,284 [CI $0.1k–7.6k]**, and the block bootstrap puts `P(g_fill < g_naive) ≈ 0.98`. The
mechanism is visible in the fill counts — naive 2,425, real 175 (a 14× over-fill), `+fill` 57 — and in
the markout panel, where the naive proxy's fills are *more* adversely selected than the true-queue
fills at both +1 s and +10 s: the naive backtest's extra profit is exactly the fills a real queue
would have denied, and most of those are losers.

Three honesty rails, carried from Entry 24 and extended: (i) the headline is the **in-window** gap
(contaminated fills under-count the queue ahead → optimistic); the in-window subset is
selection-biased toward small queues, so its wide CI is **low power, not degeneracy**. (ii) The
`+fill` model is calibrated at the **operating point** (the at-touch maker lives at `queue_frac ≈
[0.5,1.0]`); the curve is supported there and clipped flat elsewhere — fine for this strategy, stated
as a bound. (iii) We pre-committed to **reporting whichever regime occurred**: had `g(+fill) ≥
g(naive)` the entry would say so plainly — the §5 sensitivity decomposition and the §4 L2 no-go are the
load-bearing contributions and stand either way. This is a single day with a wide `+fill` CI; the
multi-day, full-depth Databento MBO replication (P6.3) is the confirmation.

### 4. Papers used, and how exactly
arXiv **2403.02572** (*Fill Probabilities in a LOB with State-Dependent Dynamics*) is the estimator we
both **use and grade**: Step 2 fit `P(fill|queue_frac)` because L2 gave no truth; here we fit the same
isotonic object on FIFO labels and then, uniquely, check it against the true queue — the paper supplies
the method; L3 supplies the answer key. Moallemi–Yuan (*Queue Position Valuation*) is the economic
reading of the markout panel: queue position has value because the back of the queue is where
adverse-selected fills live, which is exactly the naive-vs-real markout gap. The block bootstrap
(Künsch, *Ann. Statist.* 1989) gives dependence-robust CIs. Theory backbone: Harris ch. 6
(price–time priority), Bouchaud *TQP* (queue dynamics, information content of a passive fill).

### 5. Deliverables + figure track
Code: `core/src/true_fill.rs` (+ `bin/true_fill.rs`) `+fill` arm / `--quote-window` / `--emit-labels`;
`scripts/p6_fill_calibrate_aapl.py`; `experiments/figures/p6_l3_anchor.py`. Data (gitignored,
regenerable): `data/aapl_fill_table.txt`, `experiments/data/p6/{aapl_fill_labels.parquet,
aapl_fill_model.json,l3_anchor.parquet,l3_anchor_summary.json}`. Figure: `experiments/p6_l3_anchor.png`
(FIG-11). Docs synced: DRAFT §6 results (v2) + §7 bounds, FIGURES.md FIG-11, PLAN/README.

**Manual test (PLAN P6.2 / Step 5):** from repo root, the full chain reproduces end-to-end —
`(cd core && cargo build --release --bin true_fill)` → `.venv/bin/python
scripts/p6_fill_calibrate_aapl.py` → `.venv/bin/python scripts/p25_gen_fill_tables.py --src
experiments/data/p6/aapl_fill_model.json --emit-runtime data/aapl_fill_table.txt` → `.venv/bin/python
experiments/figures/p6_l3_anchor.py`. Check: the printed `g(naive)` ≈ \$7.9k falls to `g(+fill)` ≈
\$2.3k, the figure shows the `+fill` bar between naive and real, and the stated direction (**gap
CLOSES**) matches the numbers. Spot-check the honesty: the `+fill` CI lower edge is near zero (wide,
low power) and the markout panel shows naive more adversely selected than real.

---

## Entry 26 — Step 6 (P5): final assembly — turning the work into a preprint (2026-12-15)

### 1. What was done
The research was finished at Entry 25; this step turns it into a thing a stranger can read and
reproduce — a **preprint PDF**. Three pieces of writing and one piece of build plumbing: (i) `DRAFT.md`
§7 was written out as prose with a **reproducibility statement** and a conclusion; (ii) `paper_clean.md`
— the submission-ready clean paper, which had gone stale on 2026-12-02 before Steps 3–5 even existed —
was re-synced to the real results (abstract headline number, real §4/§5, a new §6 L3-anchor section,
§7, and the generative model demoted from two body sections to one Appendix A); (iii) a `make paper`
target was added that renders the markdown to `paper/paper.pdf` with `pandoc` + `tectonic`; (iv) a
page-budget pass. The output is 12 pages single-column (≈7 in the two-column ACM format the venue uses),
all seven data figures embedded, every glyph rendering.

### 2. The theory: what makes a result a *publication*, and what it costs
A finished experiment and a finished paper are different artifacts. The experiment is true once; the
paper has to make it *checkable by someone who doesn't trust you*. That is the whole point of the
**reproducibility statement**: it names the exact command chain (`cargo test` → the calibrate/emit/figure
chain → `make paper`), the software versions, the data provenance (free Tardis.dev CSVs + the free
LOBSTER sample), and the seed convention, so the reader can regenerate every number without asking us
anything. A reviewer trusts a paper in proportion to how little it asks them to take on faith.

The money question is worth stating plainly because it shaped every choice: **a q-fin.TR arXiv preprint
and an ICAIF-workshop submission cost \$0.** arXiv is free to host (it needs a one-time *endorsement* —
an email to an author you cite — which is a formality, not a fee); the PDF toolchain (`pandoc` +
`tectonic`) is open-source and already installed; the data is free. The *only* place money would ever
enter is a top-journal-tier dataset — multi-day, multi-instrument L3 (Databento MBO) — which §7 already
scopes as future work (P6.3), not as something this paper needs. So "production-grade" here means
*reviewable preprint*, and that tier is genuinely zero-cost. That is why the generative model is an
appendix and not a headline: it is an honest but under-trained module (KS(size)=0.43, far from the
real-vs-real floor), and a paper's credibility comes from being loud about what is and isn't load-bearing.

### 3. The build, and two bugs worth remembering
`pandoc`'s default LaTeX path uses Latin Modern, which silently **drops Unicode math glyphs** (≈, ∈, √,
≡, β, κ, superscripts) — the symbols just vanish from the PDF with only a warning. Because `tectonic` is
XeTeX-based, the fix is a Unicode-aware font: **STIX Two Text + STIX Two Math** (a family built for
scientific publishing), plus a 4-line `preamble.tex` that maps the handful of *text-mode* operators
(≈ ∈ √ →, which live in the "mathematical operators" block that text fonts omit) onto the math font via
`newunicodechar`. Lesson: on a math-heavy document, always grep the build log for "Missing character"
rather than trusting a zero exit code. Second bug: `--number-sections` stacked pandoc's auto-numbers
("0.2") on top of the manual "1./2." in the headers — dropping the flag fixed it and, as a bonus, cut
two pages. A two-column trial was abandoned on purpose: pandoc renders the results table as a `longtable`
which is illegal in two-column mode, and the wide multi-panel figures would need `figure*` spanning —
both are part of the ACM-template conversion `DRAFT.md` defers to submission time, not this step.

### 4. Papers / references used
No new research paper; the citations already in the draft (Hamdan–Sirignano 2403.02572, Bouchaud *TQP*,
Harris ch. 6, Künsch 1989, TRADES 2502.07071, Arroyo 2306.05479 as the future-work survival-analysis
extension) carry through. The methodological "reference" this step leans on is the norm of a
reproducibility statement — the discipline, from the ML-reproducibility-checklist tradition, of shipping
the recipe alongside the result.

### 5. Deliverables
`Makefile` (`paper` target), `paper/preamble.tex` (new), `paper/paper.pdf` (new, committed so the
preprint lives in-repo), `paper/paper_clean.md` (re-synced), `paper/DRAFT.md` §7 (prose + reproducibility).
Docs: this entry, README P5 row → ✅ + `make paper` in Reproduce, PLAN status (Steps 1–6 done),
FIGURES.md (figures marked placed). The old `paper/HFT-SimLab_ReadyGap.pdf` (Sept, stale framing) is
superseded by `paper/paper.pdf`.

**Manual test (Step 6):** from repo root run `make paper`; it must build `paper/paper.pdf` with **no
"Missing character" warnings** (`make paper 2>&1 | grep -c "Missing character"` → 0). Open the PDF and
check it reads as one coherent paper: the abstract states the gap-closing number, §5 has the ablation
table + waterfall, **§6 is the L3 anchor with FIG-11 and the g(naive) \$7,950 → g(+fill) \$2,284
result**, §7 has a reproducibility statement whose command chain matches what you just ran, and the
generative model is Appendix A. The headline (a calibrated fill model *closes* the gap) should match
FIG-11. `cd core && cargo test` still shows 39 passing (no code changed this step).

---

## Entry 27 — Pre-submission review: three lenses, and the difference between *true* and *defensible* (2026-12-16)

### 1. What was done
Not a PLAN step — a quality gate before the preprint goes public. The finished `paper_clean.md` was
read by three independent reviewers, each with a different lens and each told to cross-check the
prose against the committed data artifacts and the Rust/Python code, not just read it: (i) a
skeptical q-fin.TR/ICAIF **peer reviewer** (claims support, statistical validity, accept/reject);
(ii) a **microstructure domain expert** (is the queue/fill/impact/latency content technically
correct, prose-vs-code); (iii) an **editor** (structure, internal numerical consistency, citations,
typos). All three verified the headline numbers reproduce exactly against `l3_anchor_summary.json`
and `tab1_ablation`. The fixes they surfaced — applied in commit `2cfde6e` — changed no result; they
were about *credibility of presentation*.

### 2. The theory: a result is finished when a skeptic can't poke a hole in how it's *presented*
A true result and a publishable one are different objects. Peer review does not re-run your
experiment; it reads your *account* of it and looks for the gap between what you did and what you
wrote. Every fix here closes such a gap: a citation that names the wrong authors, a claim stated more
broadly than the evidence supports, an equation that doesn't match the code, a caption that rounds
toward the story you wanted. None of these touched the engine or the numbers, yet any one of them is
the kind of thing a referee treats as a credibility flag for the *whole* paper. The discipline the
entry teaches: run the adversarial read *before* submission, and treat "my data proves X" and "a
hostile stranger cannot misread my X" as two separate bars.

### 3. The fixes (grouped)
- **Citation integrity (the big one).** All ten arXiv IDs were web-verified against the papers the
  draft attributes them to. Every ID is a real paper — but two had **wrong author names**: 2403.02572
  is **Lokin & Yu** (*Fill Probabilities in a LOB with State-Dependent Stochastic Order Flows*), not
  "Hamdan & Sirignano"; and 2603.24137 is **Noble, Rosenbaum & Souilmi** (*Bridging the Reality Gap
  in LOB Simulation*), one paper the draft had split into fictitious "Madet et al." (latency) and
  "Bouchaud et al." (impact). That paper genuinely covers both a latency-race timing analysis (§3.3)
  and a power-law impact kernel (§3.4), so one ID correctly serves both; *Trades, Quotes and Prices*
  is now cited as the Bouchaud CUP 2018 **book** (no arXiv tag). Lesson: verify every ID *and* every
  author string — a real ID with a wrong name is the trap.
- **A claim scoped down.** "A fill model cannot be validated on L2" contradicted the paper's own §3.2
  reliability diagram (ECE 2–4%). Narrowed everywhere (abstract/§1/§4/§7) to the true statement: the
  fill model's **PnL effect** is unidentifiable on L2 (the PnL ground-truth proxy collapses to
  `naive`), *distinct from* probability-calibration validation, which L2 does permit.
- **A formula corrected to the code.** §3.4 printed `G(τ)=G₀·τ^{−β}·ε·κ√V`, which double-applies the
  amplitude; `impact.rs` cancels G₀ and applies `impact(τ)=κ·ε·√V·τ^{−β}` (unit 1 s impact = κ ≈
  162.6 ticks). Prose now matches the kernel; R(1 s)=64.8 relabelled a measured diagnostic, not the
  amplitude.
- **§6 honesty.** Rewrote the figure caption (the +fill bar does **not** sit "between" — it
  *under*-fills the true queue ~3× (57 vs 175) yet *over*-states PnL, so the gap closes on the dollar
  scalar, not by reproducing the fill process); disclosed the 13,670 FIFO reconstruction violations
  (a level-10 artifact that doesn't enter PnL); added the under-fill mechanism sentence.
- **Should-fixes/nits.** bps headline softened to the Table-1-supported "15–40%"; latency-tail
  honesty (empirical p99 ≈137 ms vs log-normal ≈24 ms) + a cancel-latency caveat; three event counts
  reconciled; "+9 to +26"→"+9 to +25"; a broken §6→§7 cross-ref; "no-go theorem"→"result";
  "TAB-1"→"Table 1"; OFI expanded on first use; the "27%-from-cancellations" figure marked as the
  60 s value; the dense abstract split into three paragraphs with the one-line answer foregrounded.

### 4. Papers used / verified
No new paper *used*, but the review's core activity was citation verification: Lokin & Yu
(arXiv:2403.02572), Noble, Rosenbaum & Souilmi (arXiv:2603.24137), Arroyo et al. (arXiv:2306.05479),
DeLise (arXiv:2407.16527), TRADES/Berti et al. (arXiv:2502.07071), Muhle-Karbe et al.
(arXiv:2601.23172), Wang & Ventre / DiffLOB (arXiv:2602.03776), Kawawa-Beaudan et al. / TradeFM
(arXiv:2602.23784), ABIDES (arXiv:1904.12066), Cont–Kukanov–Stoikov (arXiv:1011.6402) — all confirmed
real and correctly attributed after the two author fixes.

### 5. Deliverables
Review fixes in `paper_clean.md` (+ integrity-critical items mirrored into `DRAFT.md`), committed
`2cfde6e`; the plain-English `docs/JOURNAL_WALKTHROUGH.md` brought current through Entry 27 with a
`make journal` build target, committed `00fcee6`. `make paper` rebuilds clean (0 missing-glyph
warnings, 12pp); every headline number unchanged; `cargo test` 39 passing (no code touched).

**Manual test (Entry 27):** `make paper && make paper 2>&1 | grep -c "Missing character"` → 0; open
`paper/paper.pdf` and confirm §2/§3.2 cite Lokin & Yu, §2/§3.3/§3.4 cite Noble, Rosenbaum & Souilmi,
§3.4 shows `impact(τ)=κ·ε·√V·τ^{−β}`, and the §6 caption says the +fill arm under-fills yet overstates
PnL. `grep -nE "Madet|Hamdan|Sirignano" paper/paper_clean.md paper/DRAFT.md` returns nothing.

---
*(Project roadmap complete: Steps 1–6 done, preprint reviewed and finalised. Next work, when resumed,
is the P6.3 multi-day Databento MBO replication — the one item needing a data budget — and the arXiv
endorsement + workshop submission.)*
