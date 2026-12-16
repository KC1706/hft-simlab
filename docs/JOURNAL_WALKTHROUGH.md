---
title: "HFT-SimLab — The Whole Journal in Plain English"
subtitle: "A from-scratch walkthrough of the project's intellectual arc (Entries 0–27, through the finished preprint)"
date: 2026-12-16
geometry: margin=1in
fontsize: 11pt
colorlinks: true
---

# The one-sentence idea

When you test a trading strategy on historical data (a "backtest"), the result is almost
always **too optimistic** — the backtest says you'd have made money, and then you lose money
live. This project builds a market simulator that is **honest about the ways backtests lie**,
calibrates each lie against real data, and then **measures exactly how much each lie was
costing you**. That measurement is the research contribution — a number nobody has cleanly
published.

# The four lies a naive backtest tells (Entry 0)

Everything in the project is organized around four specific ways a simple backtest cheats:

1. **The fill lie.** A naive backtest fills your limit order the moment the price *touches* it.
   Reality: you are standing in a **queue** behind other orders at that price. The price often
   touches your level, fills the people ahead of you, and retreats — you get nothing. Worse,
   the fills you *do* get tend to happen right when the price is about to move against you (this
   is **adverse selection** — the "smart money" runs over your order). So naive backtests
   overstate both how *often* you fill and how *good* those fills are.
2. **The latency lie.** A backtest reacts using the exact book it is looking at. Reality: your
   order takes a few milliseconds to reach the exchange, and by then the book has changed — and
   in fast moments, other players reacted to the same signal before you.
3. **The impact lie.** Historical replay is a frozen movie: your simulated trades do not move
   the price. Reality: buying pushes the price up against you (and it partially snaps back
   afterward).
4. **The feedback lie.** Other traders would have *reacted* to your orders (pulled their quotes,
   widened spreads). A recorded tape cannot know this — only a "generative" or agent-based
   market can fake it.

Phases 2, 2, 2, and 3 attack lies 1–4 respectively; Phase 4 measures the PnL cost of each.

A couple of foundational concepts the journal sets up here:

- A **limit order book (LOB)** is just two sorted queues — buyers (bids) and sellers (asks).
  Best bid = highest buy price, best ask = lowest sell price, the gap between them is the
  **spread**. Orders match by **price-time priority**: better price first, and among equal
  prices, *whoever got there first*. That "first in line" rule is the seed of half the project.
- **L2 vs L3 data.** L2 ("market-by-price") shows aggregate volume per price level — "$60,000
  has 14 BTC total" — but not the individual orders. L3 ("market-by-order") shows every single
  order with an ID. Crypto exchanges only publish L2 to the public. **This is the central
  constraint**: since you cannot *see* the queue, you have to *model* where you would be
  standing in it. That single limitation drives the whole story, including the big plot twist at
  the end.

# Phase 0 — Get real data, run a first (losing) backtest (Entry 1)

They downloaded free Binance BTCUSDT data from Tardis.dev, converted ~7 hours of it (26.6
million events) into a compact binary format, and ran a dead-simple market-making strategy:
quote a buy and a sell around the mid-price, lean your quotes against your inventory, always be
a "maker" (never cross the spread, so you pay the lower fee).

**It lost money steadily** — about −3 basis points per trade. Why? Adverse selection again: a
passive market maker earns the tiny spread but gets run over whenever the price moves fast. The
spread you earn is less than the adverse-selection cost plus fees. This losing number is
deliberately kept — it is the **naive-baseline cell** of the final results table.

Lessons baked in early: at HFT data scale (101 million rows = 6.5 GB, more than the 8 GB
laptop's RAM), **you size your memory before you run, not after it crashes.** And when a library
misbehaves (a blank chart), **read its source** rather than guess.

# Phase 1 — Build your own order book and measurement tools (Entries 2–4)

Rather than trust someone else's code, they built their **own order book in Rust** from scratch
(`core/`), then proved it is correct.

- **Entry 2 (the book).** An L2 book is a *mirror*, not a matching engine — it just applies
  "level X now holds Y volume" updates and keeps the best-bid/best-ask pointers honest. Key
  engineering lessons: never use a floating-point price as a dictionary key (floats cannot
  represent 0.1 exactly — you key on integer "ticks" instead); and handle weird-but-normal feed
  states like "locked" (bid = ask) and "crossed" (bid > ask) books gracefully, because they are
  just temporary feed staleness.
- **Entry 3 (replay + proof).** They streamed the whole day through their book and **checked it
  level-for-level against the reference library (hftbacktest) at random timestamps — a perfect
  match.** This "parity test" is what lets them trust everything built on top. Their book runs
  at ~8.6 million events/second.
- **Entry 4 (measuring the market's fingerprint).** They measured the market's **"stylized
  facts"** — the statistical signatures every real market has:
    - The spread is pinned at exactly 1 tick 99.9% of the time → BTCUSDT is a **"large-tick"
      asset**, meaning *queue position is everything* (you cannot offer a better price, you can
      only get in line earlier). This directly refuted a guess they had written down in Entry 2
      — and the journal makes a point of that: **write predictions down so the data can grade
      them.**
    - Returns have **fat tails** (huge, rare jumps — kurtosis of 108 vs 0 for a bell curve).
    - **Order flow has long memory** — if someone has been buying, they keep buying, in a very
      predictable power-law way (because big orders get sliced into many small ones).
    - **OFI (order-flow imbalance)** — a simple measure of buying vs selling pressure at the top
      of the book — explains ~half the short-term price moves. It is the workhorse signal of
      microstructure.

This last fact sets up a deep puzzle (Bouchaud's puzzle): if order flow is *that* predictable,
why are prices not trivially forecastable? The answer previews Phase 2.4: **price impact must
decay over time in exactly the way that cancels out the predictability of flow.**

# Phase 2 — The realism layer: calibrating the three lies (Entries 5–10)

This is the heart of the project. First (Entry 5) they read the reference library's existing
queue and latency models and documented precisely *what each one assumes and how reality breaks
it*. Then they built calibrated replacements.

- **Entry 6 — Fill model (lie #1).** Since you cannot see the queue on L2 data, they
  **simulated** it: place imaginary passive orders at various queue positions every second, then
  watch the real event stream and ask "by time τ, did enough volume disappear ahead of me that I
  would have filled?" This produces **fill-probability curves**: P(fill | how far back in the
  queue you are, time horizon). Key finding: being near the front of the queue is *much* more
  valuable than the back (queue priority has "convex value"). About 27% of queue movement comes
  from *cancellations*, not trades — which the old pessimistic model completely ignored. They
  fit these curves with **isotonic regression** (a method that only requires the curve to go the
  right direction — fill chance must drop as you move further back — without assuming a specific
  shape).
- **Entry 7 — Latency model (lie #2).** They measured how long book updates take to travel from
  the exchange (median ~3.3 ms, with a heavy tail out to 137 ms). They fit a **log-normal
  distribution** and added a **"race mode"**: when a big trigger event happens, lots of traders
  react at once and their orders arrive in a ~4.4 ms scramble. A constant-latency model makes
  everyone arrive at the same instant — which erases the race entirely. Their model adds random
  jitter inside the race window so you sometimes win and sometimes lose, like real life.
- **Entry 8 — Impact model (lie #3).** They implemented the **Bouchaud propagator**: each of
  your trades shoves the price (by roughly the **square-root of size** — a remarkably universal
  law), and that shove then **decays** as a power law over time. They calibrated the size of the
  shove from data but had to take the decay exponent from the literature (β = 0.5), because you
  cannot measure the decay shape from a single trending day — honestly documented as a
  limitation.
- **Entries 9–10 — Wire it all together.** They built one backtest engine that runs a strategy
  with each realism layer toggled on or off: `naive → +fill → +latency → +impact`. Two honest
  discoveries:
    - The calibrated fill model produces **~2.7× more fills** than naive, because the naive
      "touch" rule almost never fires on quotes posted deep in the book — so a naive backtest
      *accidentally protects* a bad strategy by making it unfillable.
    - **Latency initially showed zero effect** — because at a 1-second decision grid, a 4 ms
      delay never crosses a grid boundary. Instead of hiding this, they rebuilt the fill engine
      to work in **continuous time** (Entry 10), at which point latency *did* bite: realistic
      latency fills you slightly more often but at worse moments, so PnL falls. This is the
      latency lie made quantitative.

By the end of Phase 2 they had a calibrated, ablatable simulator where each lie *measurably*
moves PnL.

# Phase 3 — A market that reacts to you (Entries 11–15)

The impact kernel (Phase 2.4) is a fixed formula. Lie #4 (feedback) needs a market that
genuinely *responds* to your orders. So they adapted **TRADES**, a **diffusion model** (same
family of AI as image generators) that learns to generate realistic market events one at a time,
conditioned on recent history. If you splice your own orders into the history, the generated
market "reacts."

This phase is mostly a saga of **getting someone else's research code to run somewhere it was
not written for**:

- **Entry 11** has a brutally honest log of **eight separate bugs** just to start training on
  Kaggle's free GPU — none about the math, all about mismatched assumptions (wrong working
  directory, a hidden multi-GPU default that crashed everything, a frozen 3-class label
  embedding that rejected their 4-class data, exploding gradients fixed by a clipping line the
  original authors had left commented out as a warning). The throughline: *porting research code
  is the work of finding a hundred buried assumptions.*
- **Entry 12** built a **scorer** using KS distance (a single number measuring how far two
  distributions are apart) — because "the two charts look similar" is how unfalsifiable
  LOB-generation papers get written. They proved the scorer works by feeding it deliberately
  broken data and confirming it flags exactly what is wrong.
- **Entries 13–14** built the plumbing to turn the model's output back into real units and score
  it. First results: the model matched the **book-derived facts** (spread, imbalance) trivially
  — but only because they were feeding it the *real* book — so only two numbers (order size and
  timing) were genuine tests, and both were bad.
- The fixes were **representation, not more training**: the model was emitting negative sizes 50%
  of the time, fixed by modeling size on a log scale (size error dropped from 0.43 → 0.089 —
  "one transform beat 15 extra epochs"). Timing was fixed by spreading out events that the feed
  had crushed onto one timestamp.
- **Entry 15** built the real test: let the model **roll its own book forward** autoregressively.
  Now spread and imbalance are genuine tests. The book stayed valid over long rollouts (did not
  collapse), spread stayed correctly tight — but **the imbalance was wrong** (the generated book
  runs bid-heavy while the real one runs ask-heavy). That is a subtle joint-dynamics failure that
  would need a bigger model to fix. Logged honestly as the remaining gap.

# Phase 4 — The ablation experiment (the intended headline) (Entries 16–19)

Now the payoff: run *multiple* strategies through the simulator and measure how much each
realism layer moves each strategy's PnL.

- **Entry 16** added a second strategy — an **OFI-momentum taker** (crosses the spread to chase
  imbalance) — alongside the market maker. Immediate clean finding: **the fill model does
  literally nothing to the taker** (a taker has no queue position — it fills instantly at the
  touch), while it is the dominant effect for the maker. So **which lie matters depends on the
  strategy** — the central argument for testing several strategies.
- **Entry 17** connected the generative market as a 5th configuration, and found an honest
  **scale ceiling**: diffusion sampling is ~2.5 ms/event, so a full trading day would take tens
  of GPU-hours — infeasible. So the generative comparison is inherently short-horizon. Flagged,
  not faked.
- **Entry 18** added a **third strategy — a tiny reinforcement-learning market maker** — so a
  reviewer cannot dismiss the hand-written robots as rigged. Two honest results: (1) the RL agent
  *did not* learn to be profitable, because *there is no profitable passive-MM regime on this
  data* — but that is fine, it is a *probe*, not a profit claim; and (2) it is the **most
  fill-sensitive** strategy, anchoring one end of a clean spectrum: taker = immune, fixed maker =
  varies with aggressiveness, learned aggressive maker = maximally sensitive.
- **Entry 19 — the plot twist.** To do this properly you need an **out-of-sample** test:
  calibrate on Day A, test on a held-out Day B. They got a free second day (June 1). And then,
  reading the metric against the actual code, they hit the wall:

  > The "ground truth" they had pre-registered — "fill a passive order only when a real trade
  > crosses it" — **is byte-identical to the `naive` config.** So the gap between naive and
  > reality is **zero by definition.** You literally cannot show "realism closes the gap to
  > reality," because *without L3 data there is no independent reality to be closer to.*

  This is **the degeneracy**. It does not kill the project — it reframes it. What they *can*
  honestly measure is the **size and direction of the correction** each realism layer applies,
  and **whether it replicates out-of-sample**. Findings that survived the held-out day: the
  **fill correction dominates and is always significant** (the naive backtest mis-estimates maker
  PnL by ~15–40%); the **taker's immunity is exact and transfers perfectly**; impact is a small
  consistent negative. What *did not* survive: a neat "sign-flip" pattern from Day A turned out to
  be a **Day-A artifact** — correctly demoted from "finding" to "day-specific observation."
  Catching that is exactly why the held-out day was a hard gate.

# Phase 6 — The L3 re-scope (Entry 20)

The only real fix for the degeneracy is **independent ground truth** = the *true* fills a passive
order would have gotten, which needs order-level **L3** data. Crypto has none public, so they
switched the empirical asset to **NASDAQ equities via LOBSTER** (the academic-standard
order-level dataset), starting with the free sample (AAPL, 2012).

**Entry 20's finding:** the free LOBSTER sample is **level-10 only** — it only records events
touching the top 10 price levels. An order resting deeper is *invisible* until the book shifts
toward it, at which point it "appears" with no submission message to replay. So you **cannot**
perfectly rebuild the book from it (~4.2% of events reference these "silent" orders). But —
crucially — a **top-of-book market maker's** orders are always in-window from start to finish, so
*their* true queue lifecycle **is** fully reconstructable. The incompleteness only bites deep
liquidity that a top-of-book maker never quotes into. This reversed the data-vendor choice: a
full order-by-order feed (Databento MBO) would be strictly better than depth-limited LOBSTER.

# The publication pivot (Entry 21)

Three expert reviews (an HFT-microstructure reviewer, an AI/stats reviewer, a publication-strategy
reviewer) all converged: the honest crypto study is salvageable, but the paper's framing
*oversold* it, the planned "minimal" L3 proof was methodologically hollow, and several
paper-vs-code claims would not survive peer review. So three decisions were made — all "do it
right":

1. **Reframe the whole paper** from "measuring the reality gap" to four honest contributions: an
   **open, ablatable simulator**; a strategy-dependent **PnL-sensitivity decomposition**; a named
   **"L2 no-go" result** (you *cannot* validate a fill model on L2 data — promoted from a buried
   footnote to a real finding); and one **properly reconstructed L3 equity anchor**.
2. **Demote the generative model** to one paragraph + an appendix (it produced no headline result
   and has that open imbalance failure).
3. **Do the L3 day properly** — a genuine order-ID FIFO reconstruction with correct equity
   accounting (penny ticks, share lots, maker rebates), not the crypto-flavored approximation.

**Step 1 of that plan is already committed** (the ablation hardening): the ablation hardened to
100 seeds, run in parallel, with the headline waterfall (FIG-9), the grid-sensitivity panel
(FIG-9b), and the stats table (TAB-1) using proper bootstrap confidence intervals and
multiple-comparison correction. The three findings — **fill dominates, taker is immune, the
Day-A sign is grid/day-specific** — all survived the harder statistics.

# Doing it right: the write-up and the real L3 anchor (Entries 22–25)

With the plan set, the next four entries executed it.

- **Entry 22 — the reframe (pure writing).** Retitled the paper to *"Which Backtest Assumption
  Costs You Most?"*, rewrote the abstract and intro around the four honest contributions, and
  audited every sentence against what the code actually does — promoting the L2 no-go from a buried
  footnote to a named result.
- **Entry 23 — teaching the simulator to speak equities.** The same Rust book and backtest were
  parameterized to handle NASDAQ equities instead of crypto: prices as integer **pennies**,
  **100-share lots**, and the real 2012 NASDAQ fee schedule (you get *paid* a small **rebate** for
  providing liquidity). The crypto results stayed byte-for-byte identical, proving the equity
  support was purely additive and broke nothing.
- **Entry 24 — the independent ground truth, at last.** The entry the whole project was waiting
  for. Using the LOBSTER **order IDs**, they replayed the real AAPL book order-by-order and tracked
  a virtual market maker's *true* queue position — who was ahead of it, who cancelled, who got
  filled. For the first time there was a **PnL_real** that was *measured* from the real queue, not
  *defined* by the naive rule, so the gap `g(naive) = |PnL_naive − PnL_real|` became a real,
  non-zero number instead of the degenerate zero. The naive backtest **over-filled the maker ~16×**
  versus the true queue. (Safety check: the naive arm still exactly reproduced the independent
  equity backtest, proving nothing else had drifted.)
- **Entry 25 — the payoff: does realism *close* the gap?** Now the three-way comparison. On the
  AAPL afternoon (calibrated on the morning, tested out-of-sample on the afternoon), the maker was
  run under three fill rules: naive (touch), the calibrated fill model, and the true FIFO queue.
  The single most important number in the project:

  > The naive backtest's error **g(naive) = \$7,950** fell to **g(+fill) = \$2,284** when the
  > calibrated fill model was switched on, with a **98%** bootstrap probability that it genuinely
  > shrank. **The realism component measurably moved the backtest closer to reality** — the first
  > time in the entire project that was demonstrated against an independent ground truth, not just
  > asserted.

  Kept honest: it is one equity day, the confidence interval is wide, and the calibrated model
  actually *under*-fills the true queue while landing closer on dollars — so the gap shrinks on the
  PnL metric, not by perfectly reproducing the fills. Stated plainly rather than glossed.

# Building the preprint (Entry 26)

With the science done, Step 6 turned it into a paper a stranger can read and reproduce. They wrote
the limitations and a full **reproducibility statement** (the exact commands, software versions, and
free data sources to regenerate every number), demoted the generative model to an appendix, and
added a one-command build (`make paper`) that renders the markdown to a PDF with free, open-source
tools (pandoc + tectonic). Cost to publish: **\$0** — arXiv hosting is free, and the only thing that
would ever cost money (a multi-day order-level dataset) is explicitly future work. Two small gotchas
got fixed along the way: the maths symbols were silently vanishing until the fonts were switched to
ones built for scientific typesetting, and the section numbers were doubling up.

# The pre-submission review (Entry 27)

Before submitting, the finished paper was run past **three independent reviewers** — one for
scientific rigor, one for microstructure correctness, one for writing — each cross-checking the
prose against the actual data and code. Every headline number held up exactly. The fixes were about
**credibility, not results**:

- **Two citations had the wrong author names** (the real arXiv papers were by different people) —
  caught by looking each one up, and corrected.
- A **claim was too strong**: "you can't validate a fill model on L2" was narrowed to "you can't
  validate its *PnL effect* on L2" — because the paper itself *does* validate the model's
  probability calibration on L2.
- The **impact formula as printed double-counted a term** (the code was right; the equation on the
  page was wrong) — corrected to match the code.
- A **figure caption overclaimed** and a **data-quality number had been left out** — both fixed, so
  the paper is loud about exactly what it did.

The lesson: a result is not finished when it is *true*; it is finished when a skeptical stranger
cannot poke a hole in how it is *presented*.

# Where it stands now — a finished, submission-ready preprint

All six steps are done. The deliverable is a **12-page preprint** (`paper/paper.pdf`) with four
honest contributions — an open ablatable simulator, a per-strategy sensitivity decomposition, the
named L2 no-go, and the one L3 anchor where realism measurably closes the gap — every figure and
number reproducible from free data at zero cost. What remains is outside the build: a one-time arXiv
endorsement email, the workshop submission, and (the one future item needing a data budget) a
multi-day replication on a full order-level feed.

# How to read the three headline figures

**FIG-9 (`experiments/p4_waterfall.png`) — the sensitivity waterfall.** Six panels, one per
strategy. The x-axis walks the ablation `naive → +fill → +lat → +impact`; the y-axis is PnL in
USDT; blue = Day A, orange = Day B, shaded band = 5th–95th percentile over 100 seeds. Read it for
three things: (i) nearly all the movement happens at the first step (`+fill`) — the fill
correction dominates; (ii) `ofi-taker` is a flat line across all configs — the taker is
structurally immune; (iii) on Day B every maker jumps up at `+fill`, but on Day A the wide maker
goes *down* — the sign is day-specific. All six strategies lose money on both days: the figure is
a *sensitivity* decomposition (how PnL moves as you add realism), not a profitability claim.

**FIG-9b (`experiments/p4_gridsweep.png`) — grid sensitivity.** The x-axis is the decision grid
(how often the strategy re-quotes) from 100 ms to 2000 ms on a log scale; the y-axis is the
`naive→+fill` correction for Day A. Finer grid → bigger correction (you place more orders, so the
gap compounds); the taker sits exactly on zero at every grid; and 1000 ms is marked as the
principled headline grid, because the fill hazard is calibrated at a 1-second horizon, so a
1-second re-quote interval makes each order's rest time match its calibrated fill probability.

**FIG-11 (`experiments/p6_l3_anchor.png`) — the L3 anchor, the project's payoff.** Three panels for
the AAPL afternoon. **Left:** afternoon PnL under the three fill rules — the naive bar deep negative
(−\$7,232), the true-queue bar slightly positive (+\$719), and the calibrated `+fill` bar higher
still (+\$3,003) — with the shrinking error gap annotated (\$7,950 → \$2,284, "gap CLOSES"). The
honest nuance: `+fill` lands *closer to truth in dollars* but actually fires *fewer* times than the
true queue, so it narrows the gap on PnL rather than by copying the fills exactly. **Middle:** the
adverse-selection "markout" — the naive backtest's extra fills are the toxic ones a real queue would
have denied you, which is *why* naive is so wrong. **Right:** the raw fill counts (naive 2,425 vs
true 175 vs calibrated 57), making the naive over-filling visible at a glance. The one-line reading:
switching on the calibrated fill model moves the backtest from badly-wrong to much-closer, measured
against a real queue — the single result the whole project was built to produce.
