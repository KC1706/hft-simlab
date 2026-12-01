---
title: "Which Backtest Assumption Costs You Most? An Open, Ablatable LOB Simulator and a Strategy-Dependent PnL-Sensitivity Study"
author: "Kunal Chandola · IIT Kharagpur"
date: "December 2026"
---

## Abstract

Backtest profitability of high-frequency strategies transfers poorly to live trading, yet the
simulation community lacks a quantitative account of *which* modelling assumption moves *which*
strategy's PnL, and by how much. We present an open, independently-ablatable limit-order-book (LOB)
simulator — queue/fill, latency, and market-impact feedback each calibrated from free public data
and each removable — and use it for a strategy-dependent PnL-sensitivity decomposition: the signed
PnL correction each assumption applies, across a maker family, an OFI taker, and a learned market
maker, on a calibration day and one held-out day. The fill/queue assumption is the dominant
correction for makers — on the held-out day worth ≈ +0.6 to +1.2 bps of traded notional — is
significant across simulator seeds for every maker, and is exactly zero for the taker (which fills
at the touch). We also report a no-go result: on level-2 data the only available fill ground truth
is byte-identical to the naive configuration, so a fill model cannot be validated on L2. To escape
it we add one properly reconstructed level-3 equity anchor (true order-ID FIFO fills on NASDAQ
LOBSTER data). Significance is reported at the seed level on a single held-out day (n = 2 days, one
symbol), not as a cross-day generalization claim.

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
   applies, per strategy, in interpretable units (bps of traded notional).
3. A named L2 no-go result: on level-2 data the only available fill ground truth is byte-identical
   to the naive configuration, so a fill model cannot be validated on L2.
4. One properly reconstructed L3 equity anchor (true order-ID FIFO fills on NASDAQ LOBSTER data),
   where an independent ground truth does exist, as the escape from the L2 no-go.

## 2. Related Work

**Reality gap and simulation fidelity.** We extend the projection/estimation/validation recipe
of Madet et al. (arXiv:2603.24137) from large-tick equities to crypto; their latency-race
timing analysis motivates the race-mode model of §3.3. ABIDES (arXiv:1904.12066) provides an
agent-based simulation precedent.

**Queue and fills.** We build on Moallemi & Yuan's treatment of queue-position value and adapt
the fill-probability estimation of Hamdan & Sirignano (arXiv:2403.02572): we follow their
virtual-order-labeling idea but fit the reduced object we actually use — P(fill | side, queue
fraction) by isotonic regression (§3.2) — not a state-conditioned surface. Richer state-conditioned
and multi-horizon fill models (e.g. the survival approach of arXiv:2306.05479) are left to future
work; arXiv:2407.16527 documents the adverse-selection drift our maker PnL exhibits.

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
(Tardis.dev first-of-month open datasets; BTCUSDT 2026-05-01 alone contains 1.01×10⁸ depth
events). Events are normalized into a fixed-width binary representation and replayed
deterministically. Two data-handling details materially affect simulation fidelity and are
enforced throughout: (i) trade events are sequenced before their induced depth deltas to
prevent double-decrementing simulated queue positions; (ii) the venue's published event
timestamps reflect message *send* time rather than match time, biasing measured feed latency
downward — we treat this as a known limitation (§6). The naive baseline configuration (constant
bilateral 10 ms latency, worst-case queue placement) yields strongly negative market-making
performance (≈ −3 bps per trade), consistent with adverse-selection-dominated fills; this cell
anchors the ablation grid of §5.

![Naive market-making baseline: cumulative PnL under constant 10 ms latency and worst-case queue
placement. The strongly negative equity curve reflects adverse-selection-dominated fills and
anchors the ablation grid.](../experiments/p0_baseline_equity.png)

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
timestamps of the evaluation day; all sampled states agree exactly. On the 2026-05-01 BTCUSDT
session (2.67×10⁷ events, 416 min), the local-view book exhibits 3,809 transiently crossing and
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
replay, later serve as the fidelity targets for the generative order-flow model (§3.6–3.7).

![Microstructure stylized facts of the BTCUSDT-perp evaluation day: heavy-tailed returns,
volatility clustering, long-memory trade signs, and the one-tick spread regime.](../experiments/p13_stylized_facts.png)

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
idea follows Hamdan & Sirignano (arXiv:2403.02572). For each resting order we estimate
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
sides and horizons of 1 s, 10 s, and 60 s.](../experiments/p22_fill_curves.png)

![Reliability diagram on the held-out second half of the evaluation day: predicted versus
realised fill rates, with expected calibration error of 2–4% across horizons and sides.](../experiments/p22_reliability.png)

On the BTCUSDT perpetual evaluation day, the unconditional fill probability for a passive order
placed at the back of the best-bid queue (normalized position *q/Q* = 1) is approximately 10%
within 1 second, 40% within 10 seconds, and 53% within 60 seconds under the any-decrease
criterion. The corresponding trade-only rates are 9%, 30%, and 38%, implying that roughly 27% of
queue-position advancement at the best level comes from cancellations rather than executions — a
contribution invisible to the risk-adverse queue model. The fill-probability surface decreases
steeply from *q/Q* ≈ 0 to *q/Q* ≈ 0.4 and then flattens, reflecting the convex value of
front-of-queue priority: a passive order at 5% depth has approximately twice the fill
probability of one placed at 100% depth over a 60-second horizon.

### 3.3 Latency model with race dynamics

The entry latency distribution is calibrated from the feed's own timestamps: for each recorded
depth and trade event, `feed_latency = local_ts − exch_ts` is a directly observable proxy for
order one-way latency on the same network path. Over 1.9 million events on the BTCUSDT-perp
evaluation day, the feed latency distribution is well approximated by a log-normal (µ = 8.30,
σ = 0.78 in log µs) with a mode of 2.2 ms, a median of 4.0 ms, and a heavy tail reaching 137 ms
at the 99th percentile. We treat the feed latency as the entry-path lower bound; the response
leg is assumed equal (symmetric network path), giving an estimated order round-trip mode of
4.4 ms.

![Calibrated feed-latency distribution (log-normal fit) and its heavy tail; the empirical
quantiles confirm the log-normal approximation.](../experiments/p23_latency_dist.png)

![Quantile–quantile plot of feed latency against the fitted log-normal, confirming the fit
across the bulk and into the tail.](../experiments/p23_latency_qq.png)

We additionally implement a race-mode component following Madet et al. (arXiv:2603.24137): after
each trigger event (best-quote change or trade exceeding a volume threshold), all orders
submitted within one estimated round-trip window are assigned a uniform arrival-time jitter
U(0, 4.4 ms) on top of the base log-normal sample. This models the empirical observation that
simultaneous reactions to the same trigger arrive at the exchange in a burst within one
round-trip, creating a race whose outcome depends on sub-millisecond ordering. The three latency
configurations — constant (baseline), log-normal (captures intraday variation), and race-aware
(adds burst dynamics) — are independently removable in the ablation of §5.

### 3.4 Impact-feedback propagator

We model market-impact feedback following Bouchaud et al. (*Trades, Quotes & Prices*;
arXiv:2603.24137): after a fill of signed volume εV, the mid-price is shifted by
G(τ) = G₀ · τ^{−β} · ε · κ√V, where G(τ) is the power-law propagator and κ√V is the square-root
impact-law amplitude. The square-root coefficient is calibrated empirically from
100-millisecond trade response on the evaluation day: E[ε · Δmid(100 ms)] as a function of √V
gives κ = 162.6 ticks/√BTC.

![Left: propagator response R(τ), anchored at R(1 s) = 64.8 ticks per unit signed volume.](../experiments/p24_propagator.png)

![Square-root impact law: mean signed mid-price response at 100 ms as a function of √V, yielding
κ = 162.6 ticks/√BTC.](../experiments/p24_sqrt_law.png)

The propagator decay exponent β = 0.5 is taken from the Bouchaud literature for large-tick
assets; single-day calibration is insufficient to identify β because the evaluation day exhibits
a strongly trending regime in which R(τ) is still rising at τ = 60 s, precluding the
deconvolution that would recover β. This limitation is stated explicitly, and multi-day
calibration is deferred to the held-out evaluation design of §4. The propagator amplitude is
anchored to R(1 s) = 64.8 ticks per unit signed volume. In simulation, the kernel accumulates
all fills in a 60-second rolling window and applies the aggregate price shift as an additive
offset to the mid-price seen by subsequent strategy logic; fills older than 60 seconds
contribute at most G(60)/G(1) = 60^{−0.5} ≈ 13% of their initial impact and are pruned.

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

### 3.6 Generative counterfactual order flow

The parametric impact kernel of §3.4 lets the recorded market respond to the agent's volume but
not to its *presence*: counterparties cannot withdraw or re-quote in reaction to the agent's
orders. To model that final feedback channel we introduce a generative order-flow model — a
conditional denoising diffusion model over order events (TRADES; Berti et al.,
arXiv:2502.07071) — that samples each successive market event from a learned distribution
conditioned on the recent event history and the current book, so that altering the conditioning
by inserting the agent's orders changes the simulated market's subsequent behaviour. A key
adaptation is required: the model is formulated for level-3 message data (per-order submissions,
cancellations, deletions, and executions), whereas public cryptocurrency feeds are level-2
(aggregate per-level quantities). We therefore synthesize a level-3-equivalent event stream from
level-2 dynamics — a level-quantity increase is mapped to a submission, a decrease to a
cancellation (or deletion if the level empties), and a trade print to an execution — and pair
each synthesized event with the contemporaneous top-ten book snapshot. Because order identities
are unobservable at level 2, the cancellation-versus-execution attribution is inferred rather
than observed, making the synthesized cancellation rate an upper bound; we treat the realism of
the resulting stream as an empirical question answered by the stylized-fact validation of §3.7
rather than asserted. The model is scoped to approximately ten million parameters and trained on
free-tier cloud GPUs with local inference on commodity hardware, so the training recipe runs at no
monetary cost; bit-exact reproduction, however, requires a committed checkpoint, and the checkpoint
we ship was trained on NASDAQ `INTC` message data rather than the crypto L2 feed used elsewhere.
The generative component is a scoped, illustrative module (demoted to an appendix), not part of the
headline result.

Training operates on a per-feature standardized representation: each continuous order and book
feature is centred and scaled to zero mean and unit variance, while the categorical event type
and side are left in their native encoding. Because standardization is affine it is exactly
invertible from the stored per-feature means and standard deviations, and we recover real-unit
events by applying that inverse; we verify the inversion by a round-trip on held-out data, which
reproduces the original to floating-point precision. The four convenience observables —
mid-price, spread, top-of-book imbalance, and volume-weighted average price — are not
de-normalized as independent quantities but recomputed from the recovered book by the identical
arithmetic used to construct the real data, guaranteeing internal consistency and ensuring any
divergence measured in §3.7 reflects book geometry rather than a mismatch in metric definitions.
Event timestamps are reconstructed by cumulating the generated inter-arrival times; since every
stylized fact is computed from first differences, the unobserved absolute time origin is
immaterial.

### 3.7 Stylized-fact validation of the generative model

Generative market models are easily made to *appear* realistic, so we hold ours to a
quantitative standard: a generated event stream is scored against held-out real data by the
two-sample Kolmogorov–Smirnov (KS) distance on each microstructure stylized fact — per-event
spread, standardized event-time mid-return (heavy tails), order size, inter-arrival time, and
top-of-book volume imbalance — together with the gap in excess kurtosis and in the power-law
slope of the trade-sign autocorrelation (long-memory order flow). The KS statistic is
distribution-free and binning-free, which matters because every fact here is heavy-tailed; it
reduces "looks realistic" to a per-fact number bounded in [0, 1] with an interpretable floor
(real-vs-real ≈ 0). Facts are measured in event time rather than on a wall-clock grid, so the
realism of the sequence is assessed separately from the realism of the inter-arrival clock
(itself scored as the dt distance). A model is deemed to reproduce a stylized fact when its KS
is near that floor; the per-fact table is the generative model's realism scorecard.

We first evaluate the model in a *conditional* mode that isolates the generated order flow from
the generated book: each sampled event is produced from a real 256-event context and paired with
the real contemporaneous book snapshot. This design has a deliberate consequence — every
stylized fact that is a deterministic function of the book (spread, mid-return and its kurtosis,
volume imbalance) is matched by construction, so its KS is trivially zero and reports nothing
about the model. The informative tests in this mode are exactly the two quantities the model
emits, order size and inter-arrival time. On a 3,000-event held-out sample from a model trained
for five epochs (validation simple-loss 0.42 → 0.37, still descending), these stand at
KS(size) = 0.43 and KS(dt) = 0.55 — far from the real-vs-real floor — with roughly half of
generated sizes falling negative before post-hoc rejection. We report this as an explicit
lower-bound checkpoint rather than a headline: it validates the full
generate → de-normalize → score pipeline while showing that flow realism requires substantially
more training, and it motivates the *unconditional* evaluation, where the model rolls its own
book forward autoregressively and the book-derived facts finally become genuine tests.

## 4. Experimental Design

*(To be finalised before Phase 4 results — pre-registered here.)* The evaluation specifies:
the strategies under test; the symbols and days; the calibration-versus-held-out split protocol;
the ablation grid over simulator configurations; the error metric (the PnL-gap distribution
against real replay); and the significance testing. Pre-registering the design before running
experiments is what makes the results credible.

## 5. Results

*(Phase 4 — forthcoming.)* The centrepiece is the ablation table reporting, for each realism
component, the marginal reduction in backtest PnL-prediction error, together with a waterfall
visualisation of per-component fidelity gains.

## 6. Limitations and Conclusion

The study is deliberately explicit about its boundaries: validation is on crypto L2 data only
and a single venue, and the fill ground truth is inference-based rather than observed from true
order identities. These constraints are stated openly; each is a candidate for extension in
future work with L3 feeds and multi-venue, multi-asset data.
