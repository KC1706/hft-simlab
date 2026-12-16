---
title: "Which Backtest Assumption Costs You Most? An Open, Ablatable LOB Simulator and a Strategy-Dependent PnL-Sensitivity Study"
author: "Kunal Chandola · IIT Kharagpur"
date: "December 2026"
---

## Abstract

Backtest profitability of high-frequency strategies transfers poorly to live trading, yet the
simulation community lacks a quantitative account of *which* modelling assumption moves *which*
strategy's PnL, and by how much. Our one-line answer: the fill/queue assumption dominates for
market makers and is exactly zero for takers, so a backtest's realism budget should be spent where
the strategy actually interacts with the book.

We present an open, independently-ablatable limit-order-book (LOB) simulator — queue/fill, latency,
and market-impact feedback each calibrated from free public data and each removable — and use it for
a strategy-dependent PnL-sensitivity decomposition: the signed PnL correction each assumption
applies, across a maker family, an order-flow-imbalance (OFI) taker, and a learned market maker, on
a calibration day and one held-out day. The fill/queue assumption is the dominant correction for
makers — on the held-out day the naive backtest understates maker PnL by roughly 15–40% — is
significant across simulator seeds for every maker, and is exactly zero for the taker, which fills
at the touch.

We also report a no-go result: on level-2 data the only available PnL ground-truth proxy is
byte-identical to the naive configuration, so the *PnL correction* of a fill model cannot be
validated against an independent ground truth on L2 — distinct from probability-calibration
validation, which L2 does permit and which we perform (§3.2). To escape the PnL-gap no-go we add one
properly reconstructed level-3 equity anchor (true order-ID FIFO fills on NASDAQ LOBSTER data), on
which the calibrated fill model measurably *closes* the gap to ground truth — from g(naive) = \$7,950
to g(+fill) = \$2,284, with block-bootstrap probability 0.98 — the first instance in the study of a
realism component reducing backtest error rather than merely moving PnL. Significance for the
sensitivity study is reported at the seed level on a single held-out day (n = 2 days, one symbol),
and the L3 anchor is a single equity day, so both are pilot-scale rather than cross-day
generalization claims.

## 1. Introduction

The gap between backtested and live performance of high-frequency strategies is a well-known
industrial problem: standard backtest metrics have limited predictive power for realised
trading outcomes (cf. the 888-strategy study on backtest metrics). Existing simulators model
fidelity components in an ad hoc manner, and no published work provides a component-wise
attribution of backtest error to specific modelling deficiencies.

This paper makes four contributions:

1. An open, independently-ablatable LOB simulator on free, reproducible data: queue/fill, latency,
   and impact-feedback layers each calibrated and each separately removable.
2. A strategy-dependent PnL-sensitivity decomposition — the signed PnL correction each assumption
   applies, per strategy (e.g. the naive backtest understating maker PnL by ≈15–40% on the held-out
   day).
3. A named L2 no-go result: on level-2 data the only available PnL ground-truth proxy is
   byte-identical to the naive configuration, so the *PnL correction* of a fill model cannot be
   validated against an independent ground truth on L2 (its probability calibration still can be).
4. One properly reconstructed L3 equity anchor (true order-ID FIFO fills on NASDAQ LOBSTER data),
   where an independent ground truth does exist, as the escape from the L2 no-go.

## 2. Related Work

**Reality gap and simulation fidelity.** We extend the projection/estimation/validation recipe
of Noble, Rosenbaum & Souilmi (arXiv:2603.24137) from large-tick equities to crypto; their
latency-race timing analysis motivates the race-mode model of §3.3. ABIDES (arXiv:1904.12066)
provides an agent-based simulation precedent.

**Queue and fills.** We build on Moallemi & Yuan's treatment of queue-position value and adapt
the fill-probability estimation of Lokin & Yu (arXiv:2403.02572): we follow their
virtual-order-labeling idea but fit the reduced object we actually use — P(fill | side, queue
fraction) by isotonic regression (§3.2) — not a state-conditioned surface. Richer state-conditioned
and multi-horizon fill models (e.g. the survival approach of Arroyo et al., arXiv:2306.05479) are
left to future work; DeLise (arXiv:2407.16527) documents the adverse-selection drift our maker PnL
exhibits.

**Impact and order flow.** We draw on the Bouchaud propagator literature and the unified theory
of order flow, impact, and volatility (arXiv:2601.23172). Cont, Kukanov & Stoikov
(arXiv:1011.6402) define OFI and show it linearly explains roughly half of short-horizon
mid-price variance; we use OFI as a pipeline-validation statistic (§3.1) and as a feature for the
learned market maker's policy (§4), not as an input to the fill model.

**Generative LOB models.** TRADES (arXiv:2502.07071), DiffLOB (arXiv:2602.03776), and TradeFM
(arXiv:2602.23784) inform the generative order-flow component (§3.6).

**Tools.** hftbacktest is the reference stack we extend; CoinTossX is a precedent for software
papers in this area.

## 3. The Simulation Stack

### 3.1 Data and book reconstruction

We use publicly available tick-level market data from Binance USDT-margined perpetual futures,
comprising every level-2 depth update and trade print with exchange and receive timestamps
(Tardis.dev first-of-month open datasets; the full 24-hour BTCUSDT 2026-05-01 feed contains
1.01×10⁸ depth updates, of which we evaluate a 416-minute session, §3.1 below). Events are
normalized into a fixed-width binary representation and replayed
deterministically. Two data-handling details materially affect simulation fidelity and are
enforced throughout: (i) trade events are sequenced before their induced depth deltas to
prevent double-decrementing simulated queue positions; (ii) the venue's published event
timestamps reflect message *send* time rather than match time, biasing measured feed latency
downward — we treat this as a known limitation (§7). The naive baseline configuration (constant
bilateral 10 ms latency, worst-case queue placement) yields strongly negative market-making
performance (≈ −3 bps per trade), consistent with adverse-selection-dominated fills; this cell
anchors the ablation grid of §5.

![Naive market-making baseline: cumulative PnL under constant 10 ms latency and worst-case queue
placement. The strongly negative equity curve reflects adverse-selection-dominated fills and
anchors the ablation grid.](../experiments/p0_baseline_equity.png){width=62%}

Book state is maintained as a market-by-price structure keyed on integer price ticks, with
absolute per-level quantity updates and explicit best-quote tracking. Our implementation is
independent of, but semantics-equivalent to, the reference reconstruction in hftbacktest —
including its treatment of transiently locked or crossed updates, which are resolved by
advancing the opposing best-quote pointer while retaining stale levels for subsequent feed
refresh rather than deleting them. Equivalence is enforced by a level-for-level comparison of
the two reconstructions over a full trading day. The simulator additionally records the
incidence of locking and crossing updates as a per-day feed-quality diagnostic, since elevated
rates indicate degraded or reordered feed data that would otherwise contaminate downstream
calibration unobserved.

The reconstruction was validated against the reference implementation by comparing the top five
price levels of both books — integer price ticks and aggregate quantities — at randomly sampled
timestamps of the evaluation day; all sampled states agree exactly. On the 416-minute 2026-05-01
BTCUSDT evaluation session (2.67×10⁷ depth-and-trade events), the local-view book exhibits 3,809
transiently crossing and
319 locking updates (≈1 per 6.5×10³ events), consistent with ordinary feed staleness rather
than data corruption. Single-threaded replay sustains ≈8.6×10⁶ events/s on commodity hardware
(Apple M2), comparable to the reference stack; at ~10³ events/s average feed rate this leaves
four orders of magnitude of headroom for the per-event model computations introduced in
§§3.2–3.4.

The evaluation data exhibits the canonical microstructure stylized facts: the spread is pinned
at one tick 99.9% of the time — BTCUSDT perpetual futures trade firmly in the large-tick
regime, making queue position the dominant execution variable — returns are heavy-tailed (1 s
excess kurtosis ≈ 10²) with pronounced volatility clustering, and trade signs are long-memory
with a sign-autocorrelation decay exponent ≈ 0.63 over four decades of lag. As a pipeline
validation, order-flow imbalance computed from our reconstruction (following Cont et al.,
arXiv:1011.6402) explains 48% of one-second mid-price variance (β ≈ 0.94 ticks per unit),
consistent with published estimates. These statistics, logged as reusable artifacts during
replay, later serve as the fidelity targets for the generative order-flow model (§3.6, Appendix A).

![Microstructure stylized facts of the BTCUSDT-perp evaluation day: heavy-tailed returns,
volatility clustering, long-memory trade signs, and the one-tick spread regime.](../experiments/p13_stylized_facts.png){width=80%}

### 3.2 Queue-position and fill-probability model

An order submitted to a price level joins the back of a FIFO queue; it fills only when all
volume ahead of it has been consumed. Naive simulators treat any touch of a price level as an
immediate fill, ignoring queue position entirely. The reference implementation (hftbacktest)
provides two L2-compatible queue models: a *risk-adverse* model that advances queue position
only on trades (ignoring cancellations), and a *probability-based* model that heuristically
attributes a fraction of cancellation-driven level decreases to orders ahead of the simulated
position, with the fraction determined by a parametric function of the queue volumes ahead and
behind. Both share a structural limitation: their probability functions are not fitted to data.
They encode qualitative assumptions — cancellations are roughly uniform across the queue —
without conditioning on any observable market state. On BTCUSDT perpetual futures, where the
spread is pinned at one tick 99.9% of the time (§3.1), queue position is the dominant execution
variable; a miscalibrated fill model directly translates to misstated strategy profitability.

We replace these heuristic models with a calibrated fill-probability estimator whose labeling
idea follows Lokin & Yu (arXiv:2403.02572). For each resting order we estimate
P(fill within τ | side, queue fraction), where the queue fraction *q/Q* ∈ [0,1] is the fraction of
resting level volume ahead of the order at arrival. The fitted object conditions on side and queue
fraction only — not on a market-state vector (the labeling pass records the spread in ticks, but on
this instrument it is one tick 99.9% of the time and carries no information; volatility and OFI are
not computed for the fill model). Estimation proceeds from L2 data alone: a simulated passive order
is inserted at a given queue position; subsequent tape events determine whether a fill would have
occurred within horizon τ, under *trade-only* and *any-decrease* labeling criteria (cancellations,
the latter case, inferred from level-quantity decreases not attributable to trades). This yields
twelve isotonic fill curves — {bid, ask} × {trade-only, any-decrease} × {1 s, 10 s, 60 s} — monotone
non-increasing in queue fraction; the ablation uses the single 1 s any-decrease curve as a
memoryless exponential hazard (§3.5).

![Empirical fill curves and fitted isotonic model, P(fill within τ | queue fraction), for both
sides and horizons of 1 s, 10 s, and 60 s.](../experiments/p22_fill_curves.png){width=60%}

![Reliability diagram on the held-out second half of the evaluation day: predicted versus
realised fill rates, with expected calibration error of 2–4% across horizons and sides.](../experiments/p22_reliability.png){width=58%}

On the BTCUSDT perpetual evaluation day, the unconditional fill probability for a passive order
placed at the back of the best-bid queue (normalized position *q/Q* = 1) is approximately 10%
within 1 second, 40% within 10 seconds, and 53% within 60 seconds under the any-decrease
criterion. The corresponding trade-only rates are 9%, 30%, and 38%, implying that at the 60-second
horizon roughly 27% of queue-position advancement at the best level comes from cancellations rather
than executions (the share is horizon-dependent — only ≈10% at 1 s) — a contribution invisible to
the risk-adverse queue model. The fill-probability surface decreases
steeply from *q/Q* ≈ 0 to *q/Q* ≈ 0.4 and then flattens, reflecting the convex value of
front-of-queue priority: a passive order at 5% depth has approximately twice the fill
probability of one placed at 100% depth over a 60-second horizon.

### 3.3 Latency model with race dynamics

The entry latency distribution is calibrated from the feed's own timestamps: for each recorded
depth and trade event, `feed_latency = local_ts − exch_ts` is a directly observable proxy for
order one-way latency on the same network path. Over 1.9 million latency-sampled events from the
BTCUSDT-perp evaluation session, the bulk of the feed-latency distribution is well approximated by a log-normal
(µ = 8.30, σ = 0.78 in log µs) with a mode of 2.2 ms and a median of 4.0 ms. The empirical tail
is heavier than the fitted law — the empirical 99th percentile is ≈137 ms versus ≈24 ms for the
log-normal — so we use the log-normal for the body and treat the tail as a known
under-fit (feed latency is plausibly a mixture or power-law-tailed). We treat the feed latency as
the entry-path lower bound; the response leg is assumed equal (symmetric network path), giving an
estimated order round-trip mode of 4.4 ms. Cancel latency is not modelled as a distinct path,
which understates a maker's exposure to being run over before a quote is pulled.

![Calibrated feed-latency distribution (log-normal fit) and its heavy empirical
tail.](../experiments/p23_latency_dist.png){width=55%}

![Quantile–quantile plot of feed latency against the fitted log-normal: the fit holds through the
bulk and the empirical tail departs upward (heavier than log-normal).](../experiments/p23_latency_qq.png){width=55%}

We additionally implement a race-mode component following Noble, Rosenbaum & Souilmi
(arXiv:2603.24137): after
each trigger event (best-quote change or trade exceeding a volume threshold), all orders
submitted within one estimated round-trip window are assigned a uniform arrival-time jitter
U(0, 4.4 ms) on top of the base log-normal sample. This models the empirical observation that
simultaneous reactions to the same trigger arrive at the exchange in a burst within one
round-trip, creating a race whose outcome depends on sub-millisecond ordering. The three latency
configurations — constant (baseline), log-normal (captures intraday variation), and race-aware
(adds burst dynamics) — are independently removable in the ablation of §5.

### 3.4 Impact-feedback propagator

We model market-impact feedback as a square-root impact law with power-law temporal decay, in the
propagator tradition of Bouchaud et al. (*Trades, Quotes and Prices*, Cambridge University Press,
2018) and using the execution-time feedback kernel of Noble, Rosenbaum & Souilmi
(arXiv:2603.24137). After a fill of signed volume εV the mid-price is shifted by
impact(τ) = κ · ε · √V · τ^{−β}, where κ√V is the square-root impact amplitude and τ^{−β} the
power-law decay. The square-root coefficient is calibrated empirically from 100-millisecond trade
response on the evaluation day: E[ε · Δmid(100 ms)] as a function of √V gives κ = 162.6 ticks/√BTC,
so a unit (1 BTC) fill shifts the mid by κ ≈ 162.6 ticks at τ = 1 s.

![Measured linear propagator response R(τ) — a shape diagnostic, with R(1 s) = 64.8 ticks per unit signed volume; the simulated kernel applies the square-root amplitude κ√V, not R.](../experiments/p24_propagator.png){width=55%}

![Square-root impact law: mean signed mid-price response at 100 ms as a function of √V, yielding
κ = 162.6 ticks/√BTC.](../experiments/p24_sqrt_law.png){width=55%}

The propagator decay exponent β = 0.5 is taken from the Bouchaud literature for large-tick
assets; single-day calibration is insufficient to identify β because the evaluation day exhibits
a strongly trending regime in which R(τ) is still rising at τ = 60 s, precluding the
deconvolution that would recover β. This limitation is stated explicitly, and multi-day
calibration is deferred to the held-out evaluation design of §4. The measured linear propagator
response R(τ) (R(1 s) = 64.8 ticks per unit signed volume) is reported as a shape diagnostic; the
amplitude the simulated kernel applies is the square-root coefficient κ = 162.6 ticks/√BTC, not R.
In simulation, the kernel accumulates all fills in a 60-second rolling window and applies the
aggregate price shift as an additive offset to the mid-price seen by subsequent strategy logic;
fills older than 60 seconds contribute at most 60^{−0.5} ≈ 13% of their initial impact (the τ^{−β}
decay) and are pruned.

### 3.5 Composing the stack: the event-level ablation simulator

The three calibrated components of §§3.2–3.4 are assembled into a single backtest in which each
is independently removable, yielding the ablation lattice evaluated in §5. A market-making
strategy is replayed against the reconstructed book; at each decision epoch it cancels and
re-quotes a passive order per side, and each resting order is subject to the calibrated fill,
latency, and impact models according to the active configuration. Fills are resolved in
**continuous event time** rather than on the decision grid: when an order is placed it is
assigned a fill instant t_fill = t_active + X, where t_active = t_decision + ℓ is the order's
arrival time under a latency draw ℓ from the model of §3.3, and X is an exponential waiting time
whose rate λ = −ln(1 − p₁) is chosen so that the probability of filling within one second equals
the calibrated fill probability p₁ = P(fill | *q*, *s*) of §3.2. An order is executed if its
fill instant precedes its cancellation at the next re-quote; otherwise it is cancelled unfilled.
Under the naive baseline, fills are instead resolved deterministically against the trade tape —
an order fills the instant a print crosses its price — reproducing the touch rule that defines
the fill lie.

Resolving fills in event time rather than per grid interval is what makes the latency component
observable: because the fill clock is measured from t_active, entry latency translates
one-to-one into a later fill instant, and a latency draw exceeding the re-quote interval removes
the fill entirely. A grid-level fill check, by contrast, is insensitive to millisecond latency
whenever the decision interval exceeds the latency scale — the effect of the latency component
then vanishes by construction, an artifact we observed and corrected. The construction is exact
in the limit of fine decision grids and degrades gracefully; the marginal PnL contribution of
the latency component strengthens monotonically as the re-quote interval approaches the latency
scale. We note two first-cut approximations, refined in §4's evaluation engine: the strategy
maintains a single resting order per side, and the exponential fill law honours only the
one-second calibrated horizon (a memoryless approximation at the 1 s horizon of the §3.2
queue-fraction fill curve; the 10 s and 60 s curves are not used in the backtest).

### 3.6 Generative counterfactual order flow (appendix module)

The parametric impact kernel of §3.4 lets the recorded market respond to the agent's traded volume
but not to its *presence*: counterparties cannot withdraw or re-quote in reaction to the agent's
orders. An optional generative order-flow module — a conditional denoising diffusion model over
order events (TRADES; Berti et al., arXiv:2502.07071), adapted to synthesize a level-3-equivalent
event stream from level-2 dynamics — addresses that final feedback channel. It is a scoped,
illustrative component rather than part of any headline result, and its construction, cost, and
stylized-fact validation are deferred to Appendix A.

## 4. Experimental Design

A backtest's realism is observable only through a strategy that uses it: the strategy is the
instrument and its PnL the reading. We therefore test three probes that stress *different* parts of
the stack, because a component that dominates one strategy's error can be irrelevant to another, and
that contrast is itself a result. (i) A **fixed-offset market maker** quoting ±k ticks around mid
with inventory skew (k ∈ {20,40,60,80} ticks) — a *maker* that rests in the queue and is therefore
sensitive to the fill, latency, and impact models. (ii) An **OFI-momentum taker** that crosses the
spread toward top-of-book order-flow imbalance — a *taker* that fills at the touch with certainty,
so the queue/fill and latency-race models are *structurally inapplicable* and only impact bites. It
is the maker's opposite. (iii) A **learned market maker** (a small REINFORCE-trained softmax policy
over standardized book/inventory features) — a state-adaptive probe trained once under the
naive-fill configuration and then evaluated *frozen* across every ablation, so the ablation measures
the component's effect and not the policy's adaptation to it.

We calibrate every component on a calibration day A and evaluate the frozen stack on a held-out day
B (both free Tardis.dev first-of-month BTCUSDT L2+trades); the split is the point, since an
in-sample gap measures overfitting rather than fidelity. The ablation grid runs each strategy ×
each configuration `{naive → +fill → +fill+latency → +fill+latency+impact}` × seeds (the fill and
latency models are stochastic, so seeds give a PnL distribution, not a point). The per-configuration
error is `g(S,D,cfg) = |PnL_sim − PnL_real|`, and we keep the full signed-error distribution over
seeds; a component "matters" when its paired per-seed bootstrap confidence interval excludes zero.

**A level-2 no-go result.** The ground-truth proxy above — the naive-fill backtest on the *real*
replayed book — is, in our implementation, *identically* the `naive` ablation configuration: both
fill a resting order only when a real trade prints through its level. Hence `PnL_sim(naive) ≡
PnL_real` and `g(naive) = 0` **by construction**. Without level-3 queue data there is no truth
independent of the naive proxy for a calibrated fill model's *PnL effect* to be *closer to*, so "the
gap closes as realism switches on" is not merely unmeasured but *unidentifiable* on any level-2-only
ground truth. This is specifically about the fill model's **PnL correction**: its **probability
calibration** can still be validated on L2 (the reliability diagram of §3.2, with 2–4% expected
calibration error), because that compares predicted fill rates to realised ones rather than to a PnL
ground truth. We promote the PnL-gap statement to a named contribution: it is a property of the data
layer, not a shortcoming of a particular simulator, and it tells practitioners that an L2 backtest's
*fill PnL* can be made *self-consistent* but never *validated* against an independent truth. The
escape is such a ground truth where one exists — true
order-ID fills on L3 — which §6 supplies for one equity day. Given the no-go, the quantity §5
honestly measures is the **signed PnL correction** each assumption applies to the naive baseline,
its seed-level significance, and whether it replicates on the held-out day.

## 5. Results

We calibrate every component on day A (2026-05-01) and evaluate the frozen stack on a held-out day B
(2026-06-01), both BTCUSDT, matched by event budget (≈26–27 M events) rather than wall-clock. All
strategies lose money net of adverse selection and maker fees on both days — passive making is
unprofitable on this instrument, a property of the data, not a claim we make — so we read the
ablation through the *correction* each component applies, not through profitability.

**Table 1. Marginal effect of each realism component on backtested PnL (USDT), 1000 ms grid, 100
seeds, BCa bootstrap 95% CI, Benjamini–Hochberg corrected; "sig" = adjusted p < 0.05.** The *fill*
column is the headline. CIs are a seed-level Monte-Carlo bootstrap on one day, not a generalization
CI; days A and B are two point estimates. The machine-regenerated table is `paper/tab1_ablation.md`.

| subject | fill ΔPnL (A) | fill ΔPnL (B, held-out) | impact ΔPnL (A / B) | latency ΔPnL (A / B) |
|---|---|---|---|---|
| OFI-taker | **+0.00** det. | **+0.00** det. | −3.80 / −2.16 (sig) | 0.00 / 0.00 |
| MM(k=20) | +1.81 [1.45,2.13] sig | **+24.92** [24.54,25.28] sig | −3.91 / −1.22 (sig) | −0.16 / +0.31 (ns) |
| MM(k=40) | +2.80 [2.27,3.27] sig | **+21.78** [21.35,22.20] sig | −1.91 / −0.53 (sig) | −0.54 / +0.20 (ns) |
| MM(k=60) | **−2.38** [−2.86,−1.87] sig | **+14.53** [14.15,14.89] sig | −1.17 / −1.05 (sig) | −0.24 / −0.22 (ns) |
| MM(k=80) | **−7.16** [−7.64,−6.70] sig | **+9.82** [9.41,10.23] sig | −1.27 / −0.58 (A sig) | +0.62 / −0.30 (ns) |
| RL-MM | +7.43 [7.02,7.83] sig | **+21.63** [21.20,22.04] sig | −3.29 / −1.68 (sig) | −0.07 / −0.16 (ns) |

![PnL across the realism ablation `{naive → +fill → +fill+latency → +fill+latency+impact}`, one
panel per strategy, calibration day A and held-out day B overlaid with seed-dispersion bands. The
fill/queue step is the dominant correction for every maker and is exactly zero for the
taker.](../experiments/p4_waterfall.png){width=92%}

Three findings, separated by how well they survive the held-out day. **(i) The fill/queue model is
the dominant correction, and its significance transfers.** For every maker, on both days, replacing
the naive trade-through rule with the calibrated P(fill | queue) model is a significant PnL
correction, never negligible; on day B it is a large positive correction (+9 to +25 USDT against
naive bases of −24 to −65), i.e. the naive backtest *understates* maker PnL by 15–40%. The queue
model fills resting orders probabilistically while they wait, not only on a full trade-through,
yielding more fills at the maker's favourable price; the magnitude scales with how much a strategy
rests in the queue. **(ii) The taker's structural immunity is exact and transfers perfectly.** The
OFI-taker's fill and latency corrections are *identically zero* on both days — a strategy that
crosses the spread fills at the touch regardless of queue position — while only its own impact bites
(−3.80 day A, −2.16 day B). This is the sharpest cross-strategy contrast in the paper. **(iii) The
*sign* of the fill correction for wide makers does not transfer — an honest negative result.** On
day A the correction flipped sign with maker width (helping tight makers, hurting wide ones); on day
B it is positive for every width, decreasing monotonically but never crossing zero. The clean day-A
sign-flip is therefore a day-specific artifact, which we demote; what survives is the truer
statement that the correction's *magnitude* is strategy- and regime-dependent, is *exactly zero* for
takers, and its *sign* for wide makers is not stable across days. Impact is a consistent small
negative correction wherever significant; latency is second-order, rarely significant on either day.
The learned maker behaves as a tight, aggressive maker, confirming the fill-sensitivity fingerprint
is a property of quoting behaviour, not of hand-chosen parameters.

The practical headline: on the held-out day the fill-model correction alone makes the naive backtest
understate maker PnL by ≈15–40% (against those strategies' small negative PnL bases), is significant
across seeds for every maker, and is exactly zero for takers — so a backtest's realism budget should
be spent where the strategy actually interacts with the book.

## 6. The L3 equity anchor (NASDAQ AAPL)

The level-2 no-go of §4 is a statement about the *data*, not the simulator: where an independent
fill ground truth exists, the fill model *can* be validated. Message-level **level-3** data provides
it. We use the free LOBSTER sample for NASDAQ **AAPL on 2012-06-21** (level-10 ITCH reconstruction),
re-using the identical Rust book, replay, and backtest — only the data adapter and a set of
instrument parameters change. Three equity mechanics are set from first principles rather than
inherited from the crypto configuration: LOBSTER prices are integer dollars × 10⁴, so quoting
granularity is a **penny** and PnL is reported in dollars by dividing out that scale; orders are
**100-share** lots with bounded inventory; and the 2012 NASDAQ maker–taker schedule pays a
**per-share rebate** for displayed liquidity (maker +\$0.0020/share, taker −\$0.0030/share), modelled
with the correct sign. The probe is an **at-the-touch** maker, appropriate for a one-penny-spread
stock, and trades are reconstructed from LOBSTER visible executions only.

We reconstruct the *true* fills of this maker from order-by-order ground truth. LOBSTER tags every
message with the `order_id` and size of the resting order it affects, which we replay into a
per-order FIFO book — one remaining-size entry per live order and a price–time queue per level. The
maker is injected as a virtual order joining the back of its quoted level; at placement we record
the shares resting ahead of it, decrement them only on cancellations or executions of those *ahead*
orders, and once they reach zero the maker is at the front and subsequent executed volume at its
price fills it. Two mechanics follow from LOBSTER's message granularity: each execution advances the
maker by only `min(size, shares_ahead)` — correct because the venue emits one message per resting
order a marketable order sweeps, so the maker fills on the next at-price execution once shares-ahead
reaches zero — and hidden executions are excluded from both queue advancement and the naive trade
prints, since undisplayed fills neither consume the displayed queue nor trade through a displayed
maker. The resulting `PnL_real` is *measured* from the real sequence of real orders ahead
of the maker rather than *defined* by the simulator, so it is the independent ground truth the §4
no-go identifies as the only escape, and `g(cfg) = |PnL_cfg − PnL_real|` becomes a genuine
measurement rather than the identity `g(naive) ≡ 0`. We state the data bounds up front: level-10
LOBSTER is incomplete, so shares ahead that cannot be attributed to an observed order id are
anonymous, and any fill whose ahead-shares were not fully observed is flagged out-of-window; we take
the in-window value as the headline because contaminated fills are optimistic, and we note that the
in-window subset is itself selection-biased toward small-queue states, so a small in-window
`g(naive)` indicates low statistical power, not a return of degeneracy. As a reconstruction-quality
diagnostic we log executions that hit an observed order not at the reconstructed front: 13,670 on
the day, a level-10-truncation artifact that does **not** enter PnL (fills depend on the per-order
`shares_ahead` counters, not on this ordering), so the 175 in-window true fills are uncontaminated.
The naive arm is validated by a byte-exact reproduction of the independent equity backtest's naive
PnL.

We then add the calibrated fill model as a third arm and ask the question the whole L3 detour is
for: does adding a realism component move the backtest *closer* to the truth? The at-the-touch maker
is run under three fill rules on one shared book, clock, and quote, at zero latency — **naive**
trade-through, **+fill** (the calibrated probabilistic model), and the **true-FIFO** ground truth.
To avoid a target mismatch the fill model is calibrated with the *same* true-FIFO rule that defines
`PnL_real`, fit as an isotonic `P(fill | queue_fraction)` on the **morning** session (to 12:45) and
evaluated out-of-sample on the **afternoon**, using in-window labels only. Confidence intervals are a
block bootstrap over fifteen-minute afternoon blocks of the running equity increments (fills are
serially correlated), nested with the `+fill` arm's fill-draw seed.

![The L3 equity anchor on NASDAQ AAPL, 2012-06-21 (afternoon, out-of-sample): afternoon PnL under
the naive, calibrated +fill, and true-FIFO fill rules with block-bootstrap gap confidence
intervals; the adverse-selection markout at +1 s/+10 s; and the afternoon fill counts. By PnL the
+fill arm (+\$3,003) sits above the true queue (+\$719), and by fill count (57) it sits below the
true queue (175): it under-fills yet over-states PnL, so the gap narrows on the PnL scalar rather
than by reproducing the fill process.](../experiments/p6_l3_anchor.png){width=98%}

On AAPL 2012-06-21 the naive proxy predicts an afternoon PnL of **−\$7,232**, the true FIFO queue
gives **+\$719** (in-window headline; −\$1,884 over all fills), and the calibrated model gives
**+\$3,003** (mean over 32 seeds, seed s.d. \$1,762). The gap to ground truth therefore falls from
**g(naive) = \$7,950** (95% block-bootstrap CI [\$4.0k, \$12.1k]) to **g(+fill) = \$2,284** ([\$0.1k,
\$7.6k]): the fill model **closes the gap**, with block-bootstrap probability **0.98** that
`g(+fill) < g(naive)`. The mechanism is explicit in the fill counts — the naive proxy books **2,425**
afternoon fills to the true queue's **175** (a 14× over-fill from assuming front-of-queue), the
calibrated arm **57** — and in the markout panel, where naive fills are more adversely selected than
true-queue fills at both +1 s and +10 s. The gap-closing is therefore established on the PnL scalar
and only weakly: the calibrated arm *under*-fills the true queue roughly threefold (57 vs 175) while
booking higher PnL, consistent with morning in-window calibration being selection-biased toward
small-queue states — so this is a shrinking of the PnL gap, not a reproduction of the true fill rate.
With that caveat it is still the first result in the study to measure, against an independent ground
truth, a realism component *reducing* backtest error rather than merely *moving* PnL. We report the
regime that occurred without overclaiming it: the result is a single equity day, the `+fill` interval
is wide with its lower edge near zero, and had `g(+fill) ≥ g(naive)` we would have reported that
straight — the sensitivity decomposition (§5) and the L2 no-go (§4) are the load-bearing
contributions and stand regardless.

## 7. Limitations, Reproducibility, and Conclusion

We are deliberately loud about the study's boundaries. The sensitivity decomposition of §5 is
validated on a single instrument, a single venue, and level-2 data, on which — as §4 proves — a fill
model's *PnL effect* cannot be validated against an independent ground truth (its probability
calibration still can, §3.2); what §5 measures is the signed PnL correction each assumption applies
and whether it replicates out-of-sample, not a closing of the reality gap. Two calibration bounds
carry through from §3: the feed latency is measured from the venue's send-time-stamped feed, which
biases the order round-trip estimate downward, and the log-normal under-fits the empirical latency
tail (p99 ≈137 ms vs ≈24 ms fitted). The L3 anchor of §6 is one equity day reconstructed from
level-10 LOBSTER data, whose
depth truncation we convert into an explicit in-window completeness bound. That anchor carries three
specific bounds: the `+fill` model is calibrated at the strategy's *operating point* (queue fraction
≈ [0.5, 1.0]) and would need a wider-support fit for a strategy that rests deeper; the block-bootstrap
intervals are wide at roughly thirteen afternoon blocks and reported at that width; and the
gap-closing *direction* holds for this day and strategy while its *magnitude* is weakly identified.
A multi-day, full-depth **Databento MBO** replication — true `order_id` on every fill, a full-depth
opening snapshot, and held-out days — is the planned confirmation and the one place the project's $0
data budget would need to be relaxed. The fill model itself conditions on side and queue fraction
only, at a single one-second memoryless horizon; conditioning on richer market state and using the
full multi-horizon curve set (e.g. the survival-analysis approach of Arroyo et al.,
arXiv:2306.05479) is a natural extension the labeling pipeline already supports.

**Reproducibility.** Every number and figure regenerates from free data with the committed code. The
Rust core builds and self-checks with `cd core && cargo test && cargo build --release` (39 tests,
including a byte-exact regression pinning the naive L3 arm to the independent equity backtest).
Table 1 and the waterfall come from the 100-seed ablation (`make ablation`, then
`experiments/figures/p4_ablation_figs.py`; the ≈1.5–2 h sweep's parquet outputs are kept so plotting
never re-runs it). The L3 anchor regenerates with `cargo build --release --bin true_fill` →
`scripts/p6_fill_calibrate_aapl.py` → `scripts/p25_gen_fill_tables.py --emit-runtime
data/aapl_fill_table.txt` → `experiments/figures/p6_l3_anchor.py`, and this PDF with `make paper`
(pandoc + tectonic). Data are free Tardis.dev BTCUSDT CSVs (via `scripts/p0_convert.py`) and the free
LOBSTER AAPL sample (via `scripts/p6_lobster_convert.py`); stochastic components use a seeded
`xorshift64*` generator, with the `+fill` sweep on spaced-odd seeds to avoid a known collision.
Software: Rust/cargo, Python 3.12 (uv), polars, scikit-learn 1.9.1, scipy, matplotlib, numba;
hardware target an 8 GB Apple M2, no GPU required.

**Conclusion.** We have presented an open, independently-ablatable LOB simulator and four results: a
strategy-dependent decomposition of which backtest assumption moves which strategy's PnL and by how
much (§5); a named level-2 no-go result showing a fill model's PnL effect is *unvalidatable* on L2
because the only PnL ground truth is byte-identical to the naive baseline (§4); one properly reconstructed level-3
equity anchor on which a calibrated fill model measurably *reduces* backtest error against true
order-ID FIFO ground truth, closing g(naive) = \$7,950 to g(+fill) = \$2,284 at block-bootstrap
probability 0.98 (§6); and a reproducible, zero-cost pipeline that produces all of the above. The
practical message is that a backtest's realism budget should be spent where the strategy actually
interacts with the book — the fill/queue model for makers, impact for takers — and that where an
independent ground truth exists, spending it there is measurably worth it.

## Appendix A. Generative counterfactual order flow

The generative module of §3.6 samples each successive market event from a learned distribution
conditioned on the recent event history and the current book, so that inserting the agent's orders
into the conditioning changes the simulated market's subsequent behaviour — the one feedback channel
the parametric impact kernel cannot capture. The model (TRADES; Berti et al., arXiv:2502.07071) is
formulated for level-3 message data, whereas public crypto feeds are level-2, so we synthesize a
level-3-equivalent stream from level-2 dynamics (a level-quantity increase → a submission, a decrease
→ a cancellation or deletion, a trade print → an execution), pairing each synthesized event with the
contemporaneous top-ten book. Because order identities are unobservable at level 2, the
cancellation-versus-execution attribution is inferred, making the synthesized cancellation rate an
upper bound; we treat the realism of the stream as an empirical question rather than assert it. The
model is scoped to ≈10 M parameters and trained on free-tier cloud GPUs at no monetary cost; the
shipped checkpoint was trained on NASDAQ `INTC` message data. Training uses a per-feature standardized
representation that is exactly invertible, and the convenience observables (mid, spread, imbalance,
VWAP) are recomputed from the recovered book by the identical arithmetic used on the real data, so
any measured divergence reflects book geometry rather than a metric mismatch.

We score realism by the two-sample Kolmogorov–Smirnov distance on each microstructure stylized fact
— spread, standardized event-time mid-return, order size, inter-arrival time, volume imbalance —
plus the gap in excess kurtosis and in the long-memory trade-sign autocorrelation slope; the KS
statistic is distribution-free, bounded in [0,1], with an interpretable real-vs-real floor near zero.
In a *conditional* mode (each event sampled from a real 256-event context and paired with the real
book), every book-derived fact is matched by construction, so the informative tests are the two
quantities the model emits: on a 3,000-event held-out sample from a five-epoch model these stand at
KS(size) = 0.43 and KS(dt) = 0.55, far from the floor. We report this as an explicit lower-bound
checkpoint — it validates the full generate → de-normalize → score pipeline while showing that flow
realism needs substantially more training — which is why the generative component is an illustrative
appendix module and not part of the headline results.
