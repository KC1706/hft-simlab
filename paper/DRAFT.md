# Which Backtest Assumption Costs You Most? An Open, Ablatable LOB Simulator and a Strategy-Dependent PnL-Sensitivity Study

*(title adopted 2026-12-02 after the publication pivot — alternatives logged in paper/NOTES.md)*

**Target venue:** ICAIF '26/'27 workshop → main track (ACM sigconf, 8 pages) · arXiv q-fin.TR preprint first.
**Format note:** content is drafted here in Markdown; converted to ACM LaTeX template at submission time.
**Status legend:** ◻ not started · ◐ drafted-with-project · ✓ frozen

---

## Abstract ◐ — *reframed 2026-12-02 (publication pivot); headline in interpretable units*

Backtest profitability of high-frequency strategies transfers poorly to live trading, yet the
simulation community lacks a quantitative account of *which* modelling assumption moves *which*
strategy's PnL, and by how much. We present an open, independently-ablatable limit-order-book (LOB)
simulator — queue/fill, latency, and market-impact feedback each calibrated from free public data
and each removable — and use it for a **strategy-dependent PnL-sensitivity decomposition**: we
measure the signed PnL correction each assumption applies, across a maker family, an OFI taker, and
a learned market maker, on a calibration day and one held-out day. The fill/queue assumption is the
dominant correction for makers — on the held-out day the naive backtest **understates maker PnL by
≈15–40%** — is statistically significant across simulator seeds for every maker, and is **exactly
zero for the taker** (which fills at the touch), the sharpest cross-strategy contrast in the study.
We also report a **no-go result**: on level-2 data the only available fill ground truth is
byte-identical to the naive configuration, so a fill model *cannot be validated* on L2 — a claim
"realism closes the backtest–live gap" is not identifiable there. To escape it we add one properly
reconstructed level-3 equity anchor (true order-ID FIFO fills on NASDAQ LOBSTER data; §6). All
results are reproducible at the cost of free data. Significance is reported at the **seed level on a
single held-out day** (n = 2 days, one symbol), not as a cross-day generalization claim.

## 1. Introduction ◐ — *reframed 2026-12-02*
- The backtest–live gap as an industrial problem (cite the 888-strategy study on backtest
  metrics' lack of predictive power; and the negative-drift-of-fills account, arXiv 2407.16527).
- Existing simulators model fidelity components ad hoc; no published work isolates how much each
  assumption moves a given strategy's PnL, nor states when such a measurement is even identifiable.
- **Contributions.** This paper makes four:
  1. **An open, independently-ablatable LOB simulator** on free, reproducible data: queue/fill,
     latency, and impact-feedback layers are each calibrated and each separately removable.
  2. **A strategy-dependent PnL-sensitivity decomposition** — the signed PnL correction each
     assumption applies, per strategy, in interpretable units (bps of traded notional), with the
     cross-strategy contrast (maker vs taker) treated as a result, not noise.
  3. **A named L2 no-go result:** on level-2 data the only available fill ground truth is
     byte-identical to the naive configuration, so a fill model cannot be *validated* on L2 — the
     "realism closes the gap" claim is not identifiable there. (Promoted from a buried
     pre-registration amendment to a stated finding; §4.)
  4. **One properly reconstructed L3 equity anchor** (true order-ID FIFO fills on NASDAQ LOBSTER
     data), where an independent ground truth *does* exist, as the escape from the L2 no-go (§6).

## 2. Related Work ◐ — *reframed 2026-12-02*
- **Reality gap & simulation fidelity:** arXiv 2603.24137 (Noble, Rosenbaum & Souilmi, *Bridging
  the Reality Gap in Limit Order Book Simulation*) gives a
  projection/estimation/validation recipe for closing the sim-to-real gap, and a latency-race
  timing analysis that motivates §3.3's race-mode model. **Novelty delta:** rather than a
  gap-closing recipe, we deliver a *component-wise PnL-sensitivity decomposition* — how much each
  assumption moves each strategy's PnL — and we name the condition under which the gap-closing
  question is not even identifiable (the L2 no-go, §4). ABIDES (arXiv 1904.12066) is the
  agent-based precedent.
- **Queue & fills:** Moallemi & Yuan (queue-position value) and arXiv 2403.02572 (Lokin & Yu,
  *Fill Probabilities in a Limit Order Book with State-Dependent Stochastic Order Flows*); our fitted model follows the latter's
  virtual-order-labeling idea but estimates the reduced object we actually use — **P(fill | side,
  queue fraction)** by isotonic regression (§3.2) — not a full state-conditioned surface. Richer
  state-conditioned and multi-horizon fill models (e.g. the convolutional-transformer survival
  approach of arXiv 2306.05479) are a direction we leave to future work. arXiv 2407.16527 (the
  negative drift of a limit-order fill) documents the adverse-selection bias our maker PnL exhibits.
- **Impact & order flow:** Bouchaud propagator literature; arXiv 2601.23172 unified theory.
  Cont, Kukanov & Stoikov (arXiv 1011.6402) define order-flow imbalance and show it linearly
  explains roughly half of short-horizon mid-price variance; we use OFI as a pipeline-validation
  statistic (§3.1) and as a feature for the learned market maker's policy (§4), **not** as an input
  to the fill model.
- **Generative LOB models:** TRADES (2502.07071); DiffLOB (2602.03776); TradeFM (2602.23784).
- **Tools:** hftbacktest (the base we extend); CoinTossX (precedent for software papers).
- *(Each project journal entry that uses a paper must also add 1–2 sentences here.)*

## 3. The Simulation Stack ◻ — *written during Phases 1–2, section per component*
*(opens with [FIG-1] architecture; intro/§2 carries [FIG-2] four-lies schematic, [FIG-3] LOB primer if space)*
- 3.1 Data and book reconstruction (Phase 1 → here) ◐
  > **Draft prose (v0, 2026-06-10):** We use publicly available tick-level market data from
  > Binance USDT-margined perpetual futures, comprising every level-2 depth update and trade
  > print with exchange and receive timestamps (Tardis.dev first-of-month open datasets;
  > BTCUSDT 2026-05-01 alone contains 1.01×10⁸ depth events). Events are normalized into a
  > fixed-width binary representation and replayed deterministically. Two data-handling
  > details materially affect simulation fidelity and are enforced throughout: (i) trade
  > events are sequenced before their induced depth deltas to prevent double-decrementing
  > simulated queue positions; (ii) the venue's published event timestamps reflect message
  > *send* time rather than match time, biasing measured feed latency downward — we treat
  > this as a known limitation (§6). The naive baseline configuration (constant bilateral
  > 10 ms latency, worst-case queue placement) yields strongly negative market-making
  > performance (≈ −3 bps per trade), consistent with adverse-selection-dominated fills;
  > this cell anchors the ablation grid of §5.
  >
  > **Draft prose (v1 addition, 2026-06-12 — book reconstruction):** Book state is maintained
  > as a market-by-price structure keyed on integer price ticks, with absolute per-level
  > quantity updates and explicit best-quote tracking. Our implementation is independent of,
  > but semantics-equivalent to, the reference reconstruction in hftbacktest — including its
  > treatment of transiently locked or crossed updates, which are resolved by advancing the
  > opposing best-quote pointer while retaining stale levels for subsequent feed refresh
  > rather than deleting them. Equivalence is enforced by a level-for-level comparison of the
  > two reconstructions over a full trading day (§3.1, validation). The simulator additionally
  > records the incidence of locking and crossing updates as a per-day feed-quality
  > diagnostic, since elevated rates indicate degraded or reordered feed data that would
  > otherwise contaminate downstream calibration unobserved.
  >
  > **Draft prose (v2 addition, 2026-06-13 — validation & throughput):** The reconstruction
  > was validated against the reference implementation by comparing the top five price
  > levels of both books — integer price ticks and aggregate quantities — at randomly
  > sampled timestamps of the evaluation day; all sampled states agree exactly. On the
  > 2026-05-01 BTCUSDT session (2.67×10⁷ events, 416 min), the local-view book exhibits
  > 3,809 transiently crossing and 319 locking updates (≈1 per 6.5×10³ events), consistent
  > with ordinary feed staleness rather than data corruption. Single-threaded replay
  > sustains ≈8.6×10⁶ events/s on commodity hardware (Apple M2), comparable to the
  > reference stack; at ~10³ events/s average feed rate this leaves four orders of
  > magnitude of headroom for the per-event model computations introduced in §§3.2–3.4.
  >
  > **Draft prose (v3 addition, 2026-06-13 — data characterization, [FIG-10]):** The
  > evaluation data exhibits the canonical microstructure stylized facts: the spread is
  > pinned at one tick 99.9% of the time — BTCUSDT perpetual futures trade firmly in the
  > large-tick regime, making queue position the dominant execution variable — returns are
  > heavy-tailed (1 s excess kurtosis ≈ 10²) with pronounced volatility clustering, and
  > trade signs are long-memory with a sign-autocorrelation decay exponent ≈ 0.63 over four
  > decades of lag. As a pipeline validation, order-flow imbalance computed from our
  > reconstruction (following Cont et al., arXiv 1011.6402) explains 48% of one-second
  > mid-price variance (β ≈ 0.94 ticks per unit), consistent with published estimates.
  > These statistics, logged as reusable artifacts during replay, later serve as the
  > fidelity targets for the generative order-flow model (§3.5).
- 3.2 Queue-position and fill-probability model + calibration (P2.2 → here) — [FIG-4] ◐
  > **Draft prose (v0, 2026-06-13 — model survey and motivation):**
  > An order submitted to a price level joins the back of a FIFO queue; it fills only when
  > all volume ahead of it has been consumed. Naive simulators treat any touch of a price
  > level as an immediate fill, ignoring queue position entirely. The reference implementation
  > (hftbacktest) provides two L2-compatible queue models: a *risk-adverse* model that
  > advances queue position only on trades (ignoring cancellations), and a *probability-based*
  > model that heuristically attributes a fraction of cancellation-driven level decreases to
  > orders ahead of the simulated position, with the fraction determined by a parametric
  > function of the queue volumes ahead and behind (power-law or log variants). Both models
  > share a structural limitation: their probability functions are not fitted to data. They
  > encode qualitative assumptions — cancellations are roughly uniform across the queue —
  > without conditioning on any observable market state. On BTCUSDT perpetual futures, where
  > the spread is pinned at one tick 99.9% of the time (§3.1), queue position is the dominant
  > execution variable; a miscalibrated fill model directly translates to misstated strategy
  > profitability.
  >
  > We replace these heuristic models with a calibrated fill-probability estimator whose
  > labeling idea follows arXiv 2403.02572. For each resting order we estimate
  > **P(fill within τ | side, queue fraction)**, where the queue fraction q/Q ∈ [0,1] is the
  > fraction of resting level volume ahead of the order at arrival (0 = front, 1 = back). The
  > object we fit and ship is deliberately reduced: it conditions on side and queue fraction
  > only — *not* on a market-state vector. (The labeling pass additionally records the spread in
  > ticks, but on this instrument the spread is one tick 99.9% of the time (§3.1), so it carries
  > essentially no information and is not used; short-horizon volatility and order-flow imbalance
  > are not computed for the fill model. Conditioning the fill surface on richer market state is
  > left to future work, §6.) Estimation proceeds from L2 data alone: a simulated passive order
  > is inserted at a given queue position; subsequent tape events determine whether a fill would
  > have occurred within horizon τ, under two labeling criteria — *trade-only* (the level is
  > consumed past the order's position by trade prints) and *any-decrease* (cancellations, inferred
  > from level-quantity decreases not attributable to trades, also advance the queue). This yields
  > labeled (side, q/Q, τ, outcome) tuples from which we fit **twelve isotonic fill curves** —
  > {bid, ask} × {trade-only, any-decrease} × {1 s, 10 s, 60 s} — monotone non-increasing in queue
  > fraction (isotonic regression; queue priority has only positive value). [FIG-4a] shows the
  > fitted curves; [FIG-4b] shows the reliability diagram on the held-out second half of the day
  > (per-horizon expected calibration error reported on the figure). The ablation of §5 uses the
  > single **1 s any-decrease** curve, applied as a memoryless exponential hazard (§3.5); the other
  > eleven curves are calibrated artifacts we expose but do not wire into the headline backtest.
  > Calibration details and the labeled-dataset construction are described in §A.1 (appendix).
  >
  > **Draft prose (v1 addition, 2026-06-13 — empirical fill statistics):** On the BTCUSDT
  > perpetual evaluation day, the unconditional fill probability for a passive order placed at
  > the back of the best-bid queue (normalized position q/Q = 1) is approximately 10% within
  > 1 second, 40% within 10 seconds, and 53% within 60 seconds under the any-decrease
  > criterion. The corresponding trade-only rates are 9%, 30%, and 38%, implying that
  > roughly 27% of queue-position advancement at the best level comes from cancellations
  > rather than executions — a contribution invisible to the risk-adverse queue model.
  > The fill-probability surface decreases steeply from q/Q ≈ 0 to q/Q ≈ 0.4 and then
  > flattens, reflecting the convex value of front-of-queue priority: a passive order at
  > 5% depth has approximately 2× the fill probability of one placed at 100% depth over
  > a 60-second horizon.
- 3.3 Latency model with race dynamics + calibration (P2.3 → here) — [FIG-5] ◐
  > **Draft prose (v0, 2026-06-13 — feed latency calibration and race model):**
  > The entry latency distribution is calibrated from the feed's own timestamps: for each
  > recorded depth and trade event, `feed_latency = local_ts − exch_ts` is a directly
  > observable proxy for order one-way latency on the same network path. Over 1.9 million
  > events on the BTCUSDT-perp evaluation day, the feed latency distribution is well
  > approximated by a log-normal (µ = 8.30, σ = 0.78 in log µs) with a mode of 2.2 ms,
  > a median of 4.0 ms, and a heavy tail reaching 137 ms at the 99th percentile [FIG-5a].
  > We treat the feed latency as the entry-path lower bound; the response leg is assumed
  > equal (symmetric network path), giving an estimated order round-trip mode of 4.4 ms.
  >
  > We additionally implement a race-mode component following Noble, Rosenbaum & Souilmi
  > (arXiv 2603.24137): after each
  > trigger event (best-quote change or trade exceeding a volume threshold), all orders
  > submitted within one estimated round-trip window are assigned a uniform arrival-time
  > jitter U(0, 4.4 ms) on top of the base log-normal sample. This models the empirical
  > observation that simultaneous reactions to the same trigger arrive at the exchange in a
  > burst within one round-trip, creating a race whose outcome depends on sub-millisecond
  > ordering. The three latency configurations — constant (baseline), log-normal (captures
  > intraday variation), race-aware (adds burst dynamics) — are independently removable in
  > the ablation of §5.
- 3.4 Impact-feedback propagator + calibration (P2.4 → here) — [FIG-6] ◐
  > **Draft prose (v0, 2026-06-13 — propagator calibration):**
  > We model the market-impact feedback as a square-root impact law with power-law temporal
  > decay, in the propagator tradition of Bouchaud et al. (*Trades, Quotes and Prices*,
  > Cambridge University Press, 2018) and using the execution-time feedback kernel of Noble,
  > Rosenbaum & Souilmi (arXiv 2603.24137): after a fill of signed volume εV the mid-price is
  > shifted by impact(τ) = κ × ε × √V × τ^{−β}, where κ√V is the square-root impact amplitude
  > and τ^{−β} the power-law decay. (Note: G₀ cancels in the implemented kernel, so the 1 s
  > unit-fill impact is κ ≈ 162.6 ticks; the earlier G₀·R(1 s)=64.8 framing was a prose error.)
  > The square-root coefficient is
  > calibrated empirically from 100-millisecond trade response on the evaluation day:
  > E[ε × Δmid(100ms)] as a function of √V gives κ = 162.6 ticks/√BTC [FIG-6b].
  > The propagator decay exponent β = 0.5 is taken from the Bouchaud literature for
  > large-tick assets; single-day calibration is insufficient to identify β because the
  > evaluation day exhibits a strongly trending regime in which R(τ) is still rising at
  > τ = 60 s, precluding the deconvolution that would recover β. This limitation is
  > stated explicitly and multi-day calibration is deferred to the held-out evaluation
  > design of §4. The propagator amplitude is anchored to R(1s) = 64.8 ticks per unit
  > signed volume [FIG-6a]. In simulation, the kernel accumulates all fills in a 60-second
  > rolling window and applies the aggregate price shift as an additive offset to the
  > mid-price seen by subsequent strategy logic; fills older than 60 seconds contribute
  > at most G(60)/G(1) = 60^{−0.5} ≈ 13% of their initial impact and are pruned.
- 3.5 Composing the stack: the event-level ablation simulator (P2.5–P2.6 → here) ◐
  > **Draft prose (v0, 2026-06-28 — integration and fill execution):**
  > The three calibrated components of §§3.2–3.4 are assembled into a single backtest in
  > which each is independently removable, yielding the ablation lattice evaluated in §5.
  > A market-making strategy is replayed against the reconstructed book; at each decision
  > epoch it cancels and re-quotes a passive order per side, and each resting order is
  > subject to the calibrated fill, latency, and impact models according to the active
  > configuration. Fills are resolved in **continuous event time** rather than on the
  > decision grid: when an order is placed it is assigned a fill instant
  > t_fill = t_active + X, where t_active = t_decision + ℓ is the order's arrival time under
  > a latency draw ℓ from the model of §3.3, and X is an exponential waiting time whose rate
  > λ = −ln(1 − p₁) is chosen so that the probability of filling within one second equals the
  > calibrated fill probability p₁ = P(fill | side, queue fraction) of §3.2. An order is executed if its fill
  > instant precedes its cancellation at the next re-quote; otherwise it is cancelled unfilled.
  > Under the naive baseline, fills are instead resolved deterministically against the trade
  > tape — an order fills the instant a print crosses its price — reproducing the touch rule
  > that defines the fill lie.
  >
  > Resolving fills in event time rather than per grid interval is what makes the latency
  > component observable: because the fill clock is measured from t_active, entry latency
  > translates one-to-one into a later fill instant, and a latency draw exceeding the
  > re-quote interval removes the fill entirely. A grid-level fill check, by contrast, is
  > insensitive to millisecond latency whenever the decision interval exceeds the latency
  > scale — the effect of the latency component then vanishes by construction, an artifact we
  > observed and corrected. The construction is exact in the limit of fine decision grids and
  > degrades gracefully; the marginal PnL contribution of the latency component strengthens
  > monotonically as the re-quote interval approaches the latency scale. We note two
  > first-cut approximations, refined in §4's evaluation engine: the strategy maintains a
  > single resting order per side, and the exponential fill law honours only the one-second
  > calibrated horizon (a memoryless approximation at the 1 s horizon of the §3.2 queue-fraction
  > fill curve; the 10 s and 60 s curves are not used in the backtest). Quantitative ablation
  > results appear in §5.
- 3.6 Generative counterfactual order flow (Phase 3 → here) — [FIG-7] ◐
  > **Draft prose (v0, 2026-06-28 — model and data adaptation):**
  > The parametric impact kernel of §3.4 lets the recorded market respond to the agent's
  > volume but not to its *presence*: counterparties cannot withdraw or re-quote in reaction
  > to the agent's orders. To model that final feedback channel we introduce a generative
  > order-flow model — a conditional denoising diffusion model over order events (TRADES;
  > Berti et al., arXiv 2502.07071) — that samples each successive market event from a
  > learned distribution conditioned on the recent event history and the current book, so
  > that altering the conditioning by inserting the agent's orders changes the simulated
  > market's subsequent behaviour. A key adaptation is required: the model is formulated for
  > level-3 message data (per-order submissions, cancellations, deletions and executions),
  > whereas public cryptocurrency feeds are level-2 (aggregate per-level quantities). We
  > therefore synthesize a level-3-equivalent event stream from level-2 dynamics — a level
  > quantity increase is mapped to a submission, a decrease to a cancellation (or deletion if
  > the level empties), and a trade print to an execution — and pair each synthesized event
  > with the contemporaneous top-ten book snapshot. Because order identities are unobservable
  > at level 2, the cancellation-versus-execution attribution is inferred rather than
  > observed, making the synthesized cancellation rate an upper bound; we treat the realism of
  > the resulting stream as an empirical question answered by the stylized-fact validation of
  > §3.7 rather than asserted. The model is scoped to approximately ten million parameters and
  > trained on free-tier cloud GPUs with local inference on commodity hardware, so the training
  > recipe runs at no monetary cost; we note, however, that bit-exact reproduction requires a
  > committed checkpoint (the free Tardis.dev tier is not a stable re-download), and the
  > checkpoint we ship was trained on NASDAQ `INTC` message data rather than on the crypto L2
  > feed used elsewhere in this paper — the generative component is therefore a scoped,
  > illustrative module (demoted to an appendix; see §3.6 note), not part of the headline result.
  >
  > **Draft prose (v1 addendum, 2026-06-29 — normalization and its inverse):** Training
  > operates on a per-feature standardized representation: each continuous order and book
  > feature is centred and scaled to zero mean and unit variance, while the categorical event
  > type and side are left in their native encoding. Because standardization is affine it is
  > exactly invertible from the stored per-feature means and standard deviations, and we
  > recover real-unit events by applying that inverse; we verify the inversion by a round-trip
  > on held-out data, which reproduces the original to floating-point precision. The four
  > convenience observables — mid-price, spread, top-of-book imbalance and volume-weighted
  > average price — are not de-normalized as independent quantities but recomputed from the
  > recovered book by the identical arithmetic used to construct the real data, guaranteeing
  > internal consistency and ensuring any divergence measured in §3.7 reflects book geometry
  > rather than a mismatch in metric definitions. Event timestamps are reconstructed by
  > cumulating the generated inter-arrival times; since every stylized fact is computed from
  > first differences, the unobserved absolute time origin is immaterial.
- 3.7 Stylized-fact validation of the generative model — [FIG-7] ◐
  > **Draft prose (v0, 2026-06-28 — quantitative realism scoring):**
  > Generative market models are easily made to *appear* realistic, so we hold ours to a
  > quantitative standard: a generated event stream is scored against held-out real data by
  > the two-sample Kolmogorov–Smirnov distance on each microstructure stylized fact —
  > per-event spread, standardized event-time mid-return (heavy tails), order size,
  > inter-arrival time, and top-of-book volume imbalance — together with the gap in excess
  > kurtosis and in the power-law slope of the trade-sign autocorrelation (long-memory order
  > flow). The KS statistic is distribution-free and binning-free, which matters because every
  > fact here is heavy-tailed; it reduces "looks realistic" to a per-fact number bounded in
  > [0,1] with an interpretable floor (real-vs-real ≈ 0). Facts are measured in event time
  > rather than on a wall-clock grid, so the realism of the sequence is assessed separately
  > from the realism of the inter-arrival clock (itself scored as the dt distance). A model is
  > deemed to reproduce a stylized fact when its KS is near that floor; the per-fact table is
  > the generative model's realism scorecard.
  >
  > **Addendum (v1, 2026-07-20 — first-pass conditional scoring):** We first evaluate the model
  > in a *conditional* mode that isolates the generated order flow from the generated book: each
  > sampled event is produced from a real 256-event context and paired with the real
  > contemporaneous book snapshot. This design has a deliberate consequence — every stylized
  > fact that is a deterministic function of the book (spread, mid-return and its kurtosis,
  > volume imbalance) is matched *by construction*, so its KS is trivially zero and reports
  > nothing about the model. The informative tests in this mode are exactly the two quantities
  > the model emits, order size and inter-arrival time. On a 3,000-event held-out sample from a
  > model trained for five epochs (validation simple-loss 0.42→0.37, still descending), these
  > stand at KS(size)=0.43 and KS(dt)=0.55 — far from the real-vs-real floor — with roughly half
  > of generated sizes falling negative before post-hoc rejection. We report this as an explicit
  > lower-bound checkpoint rather than a headline: it validates the full generate→de-normalize→
  > score pipeline while showing that flow realism requires substantially more training, and it
  > motivates the *unconditional* evaluation (§3.8, forthcoming), where the model rolls its own
  > book forward autoregressively and the book-derived facts finally become genuine tests.

*All figure content, axes, captions, and the raw data each phase must log are fully specified
in `paper/FIGURES.md` — figures are designed before the data exists.*

## 4. Experimental Design ◑ — *written during Phase 4 setup, BEFORE results* — [FIG-8]

**Strategies under test (the probes).** A backtest's realism is only observable through a strategy
that uses it: the strategy is the instrument and its PnL the reading. We deliberately test strategies
that stress *different* parts of the stack, because a realism component that dominates one strategy's
error can be irrelevant to another — and that contrast is itself a result, not noise. Three subjects:
1. **Fixed-offset market maker (MM)** — quotes ±k ticks around mid with inventory skew (k ∈
   {20,40,60,80} ticks as strategy variants). A *maker*: it rests in the queue, so it is sensitive to
   the fill-probability model, to latency, and to impact.
2. **OFI-momentum taker** — crosses the spread toward top-of-book order-flow imbalance past a
   threshold. A *taker*: it fills at the touch with certainty, so the queue/fill and latency-race
   models are **structurally inapplicable** to it; only impact bites. It is the maker's opposite.
3. **Learned market maker (RL-MM)** — a small policy (linear softmax over standardized features:
   book imbalance, inventory, spread, short-horizon return) selecting a half-spread/skew action each
   decision step, trained by REINFORCE with an inventory-penalized reward. It is a *learned*, state-
   adaptive probe: the finding must not depend on hand-picked parametric rules, so a policy chosen by
   optimization rather than by the authors is the harder-to-dismiss third subject.

   *Method caveat (stated, not buried):* the RL policy is trained once, under the **naive-fill**
   configuration, and then evaluated **frozen** across every ablation configuration. Latency and
   impact are intentionally excluded from training so the policy is not tuned to a particular realism
   toggle — otherwise the ablation would measure the policy's adaptation rather than the component's
   effect. Training in the simplest configuration and evaluating in the full stack is a standard
   sim-to-sim transfer; we report it as such. The policy is trained on the calibration day only; the
   held-out day is never seen during training.

**Symbols / days.** Calibrate every component on day A; evaluate on a held-out day B (both free
Tardis.dev first-of-month BTCUSDT L2+trades). The split is the point: an in-sample gap measures
overfitting, not fidelity.

**Ablation grid.** Each strategy × each simulator configuration
`{naive → +fill → +fill+latency → +fill+latency+impact}` × seeds (the calibrated fill and latency
models are stochastic; seeds give a PnL distribution, not a point).

**Error metric.** Ground truth is the naive-fill backtest on the *real* replayed book of day B — a
documented proxy, since crypto L2 lacks true order-ID queue positions. The per-configuration gap is
`g(S,D,cfg) = |PnL_sim − PnL_real|`; we keep the full signed-error distribution over seeds, not just
the mean.

> **Result (the L2 no-go): a fill model cannot be validated on level-2 data.** The ground-truth
> proxy above — "naive-fill on the real book" — is, in our implementation, *identically* the `naive`
> ablation configuration: both fill a resting order only when a real trade prints through its level.
> Hence `PnL_sim(naive) ≡ PnL_real` and `g(naive) = 0` **by construction**. Without level-3 queue
> data there is no truth independent of the naive proxy for a calibrated fill model to be *closer
> to*, so "the gap closes as realism switches on" is **not identifiable** on L2 — not merely
> unmeasured here, but unmeasurable with any L2-only ground truth. We state this as a contribution
> (§1.3): it is a property of the data layer, not a shortcoming of a particular simulator, and it
> tells practitioners that an L2 backtest can be made *self-consistent* but never *validated* on
> fills. (Entry 19 recorded this first as a pre-registration amendment; we promote it to a named
> result.) The escape is an independent ground truth where one exists — true order-ID fills on L3 —
> which §6 supplies for one equity day.
>
> Given the no-go, the quantity §5 honestly measures is the **signed PnL correction** each assumption
> applies to the naive baseline, its seed-level significance, and **whether that correction replicates
> on the held-out day**: "does adding an assumption change the backtested PnL, by how much, for which
> strategies, and does it transfer across days?" replaces "does realism close a gap?".

**Significance.** Paired (per-seed) bootstrap confidence intervals on each component's marginal
effect; a component "matters" when its CI excludes zero. Deterministic effects (e.g. the taker's
exactly-zero fill/latency sensitivity) collapse to a point, which is the honest report there.

- *(Pre-registering the design in this section before running experiments is what makes the
  results credible — and is good scientific hygiene reviewers reward.)*

## 5. Results ◐ — *Phase 4* — [FIG-9] waterfall + [TAB-1] ablation table

We calibrate every component on day A (`2026-05-01`) and evaluate the frozen stack on a held-out day
B (`2026-06-01`), both BTCUSDT; the days are matched by event budget (≈26–27 M events) rather than
wall-clock, since day B is ≈1.5× more active per unit depth (§4, day B is a 4.46 h window). All
strategies lose money net of adverse selection and maker fees on both days (passive making is
unprofitable on this instrument — a property of the data, not a result we claim), so we read the
ablation through the *correction* each component applies, not through profitability.

**[TAB-1] Marginal effect of each realism component on backtested PnL (USDT), decision grid
1000 ms, 100 seeds, BCa bootstrap 95% CI, Benjamini–Hochberg-corrected across tests; "sig" =
BH-adjusted p < 0.05.** The *fill* column is the headline. CIs are a **seed-level Monte-Carlo
bootstrap on one day**, not a generalization CI (§4); days A/B are two point estimates. The full
machine-regenerated table is `paper/tab1_ablation.md` (one command: `p4_ablation_figs.py`).
*(Prose below is refreshed to these values in the reframe; point-values updated here first.)*

| subject | fill ΔPnL (day A) | fill ΔPnL (day B, held-out) | impact ΔPnL (A / B) | latency ΔPnL (A / B) |
|---|---|---|---|---|
| OFI-taker | **+0.00** det. | **+0.00** det. | −3.80 / −2.16 (sig both) | 0.00 / 0.00 |
| MM(½=20) | +1.81 [1.45,2.13] sig | **+24.92** [24.54,25.28] sig | −3.91 / −1.22 (sig both) | −0.16 / +0.31 (ns) |
| MM(½=40) | +2.80 [2.27,3.27] sig | **+21.78** [21.35,22.20] sig | −1.91 / −0.53 (sig both) | −0.54 / +0.20 (ns) |
| MM(½=60) | **−2.38** [−2.86,−1.87] sig | **+14.53** [14.15,14.89] sig | −1.17 / −1.05 (sig both) | −0.24 / −0.22 (ns) |
| MM(½=80) | **−7.16** [−7.64,−6.70] sig | **+9.82** [9.41,10.23] sig | −1.27 / −0.58 (A sig, B ns) | +0.62 / −0.30 (ns) |
| RL-MM (learned) | +7.43 [7.02,7.83] sig | **+21.63** [21.20,22.04] sig | −3.29 / −1.68 (sig both) | −0.07 / −0.16 (ns) |

Three findings, separated by how well they survive the held-out day.

**(i) The fill/queue model is the dominant correction, and its significance transfers; its magnitude
is large and regime-dependent.** For every maker, on both days, switching the naive trade-through
rule to the calibrated P(fill | queue) model is a statistically significant PnL correction — never
negligible. On day B it is a *large positive* correction for every maker (+9 to +26 USDT against
naive PnL bases of −24 to −65), i.e. the naive backtest **understates** maker PnL by 15–40 %. The
economic reading (§3.2, Bouchaud TQP ch. 6): the queue model fills resting orders probabilistically
while they wait, not only on a full trade-through, yielding more fills at the maker's favorable
quoted price. The magnitude scales with how much a strategy rests in the queue — largest for the
tight fixed maker and the learned maker, smallest for the widest maker.

**(ii) The taker's structural immunity is exact and transfers perfectly.** The OFI-taker's fill and
latency corrections are *identically zero* on both days: a strategy that crosses the spread fills at
the touch regardless of queue position, so neither the queue model nor the latency race can move it;
only its own market impact bites (−3.80 day A, −2.16 day B, significant both). This is the sharpest
cross-strategy contrast in the paper and it transfers exactly, because it is a property of the
strategy's interaction with the book, not of the day.

**(iii) The *sign* of the fill correction for wide makers does *not* transfer — an honest negative
result.** On day A the fill correction flipped sign with maker width (helping tight makers, +2.16,
but *hurting* wide makers, −8.10). On day B it is positive for *every* width, decreasing
monotonically (+25.72 → +9.05) but never crossing zero. The clean day-A sign-flip is therefore a
day-specific artifact, not a robust finding; we demote it accordingly. What survives is the weaker,
truer statement: the fill correction's **magnitude** is strategy- and regime-dependent (largest for
tight/adaptive makers, smallest for wide ones), it is **exactly zero** for takers, and its **sign**
for wide makers is not stable across days. Catching this is precisely what the held-out day is for.

*Impact* is a consistent small negative correction wherever significant (taker −2 to −4; tight and
learned makers −3 to −4.5) and transfers in sign and rough magnitude. *Latency* is second-order:
rarely significant on either day. The learned RL-MM behaves as a tight, aggressive maker — it anchors
the high-fill-sensitivity end of the spectrum (+7.52 day A, +23.11 day B) and tracks the tight fixed
maker, confirming the fingerprint is a property of the quoting behavior the policy learned, not of
hand-chosen parameters. It is a *probe*, not a profitability result (§4 caveat).

> **[FIG-9]** waterfall: PnL vs config `{naive→+fill→+fill+latency→+fill+latency+impact}`, one panel
> per strategy, day A and day B overlaid, seed-dispersion bands — to be rendered from
> `experiments/ablation/results.parquet` (day A) and `results_dayB.parquet` (day B).

*Headline sentence (candidate, wording TBD): the fill-model correction alone is worth ≈ +0.6 to
+1.2 bps of traded notional for market makers on a held-out day (a 15–40 % swing against those
strategies' small negative PnL bases), is significant across seeds for every maker, and is exactly
zero for takers — so a backtest's realism budget should be spent where the strategy actually
interacts with the book.*

## 6. The L3 equity anchor (NASDAQ AAPL) ◑ — *the escape from the L2 no-go* — [FIG-11]

> **Draft prose (v0, 2026-12-02 — equity mechanics; results follow in a later revision):**
> The L2 no-go of §4 is a statement about the *data*, not the simulator: where an independent fill
> ground truth exists, the fill model *can* be validated. Message-level **L3** data provides it. We
> use the free LOBSTER sample for NASDAQ **AAPL on 2012-06-21** (level-10 ITCH reconstruction),
> re-using the identical Rust book, replay and backtest — only the data adapter and a set of
> instrument parameters change. Three equity mechanics matter and are set from first principles,
> not inherited from the crypto configuration. (i) *Prices and ticks:* LOBSTER prices are integer
> dollars×10⁴, so each integer is its own book level and the strategy's quoting granularity is a
> **penny** (10⁴ units); PnL is reported in dollars by dividing by that scale. (ii) *Size:* orders
> are **100-share** lots with a bounded inventory. (iii) *Fees:* unlike the crypto bps-of-notional
> fee, the 2012 NASDAQ maker–taker schedule pays a **per-share rebate** for displayed liquidity
> (maker +$0.0020/share, a credit; taker −$0.0030/share), which we model with the correct sign. The
> probe is an **at-the-touch** maker — it rests at the best bid/offer rather than quoting a wide
> mid-offset, appropriate for a one-penny-spread stock. Trades are reconstructed from LOBSTER
> visible executions only (hidden executions are excluded as they do not interact with a
> top-of-book maker), with the aggressor side taken as the opposite of the executed resting order's
> side. A naive run (fills only on a real trade-through, zero-latency) establishes the baseline on
> which §6's anchor comparison — naive vs calibrated-fill vs the true order-ID FIFO fills — is
> built. *(The anchor result and figure are produced in the following step; this subsection records
> the mechanics so they are stated before the numbers.)*

> **Draft prose (v1, 2026-12-02 — the true-FIFO reconstruction; methods, the result follows in §6
> results / FIG-11, Step 5):**
> We reconstruct the *true* fills of the at-the-touch maker from order-by-order ground truth. LOBSTER
> tags every message with the `order_id` of the resting order it affects and that order's size, which
> we replay into a per-order FIFO book — one remaining-size entry per live order and a price–time
> queue per level. The maker is injected as a virtual order joining the back of its quoted level; at
> placement we record the shares resting ahead of it and the set of ahead order ids. Those
> shares-ahead are decremented only by cancellations or executions of ahead orders — a cancel or
> execution of an order that joined behind the maker does not advance it — and once they reach zero
> the maker is at the front, so subsequent executed volume at its price fills it, with partial fills
> accumulated to the lot. The resulting PnL, `PnL_real`, is *measured* from the real sequence of real
> orders ahead of the maker rather than *defined* by the simulator; it is therefore the independent
> ground truth the §4 no-go identifies as the only escape, and `g(cfg) = |PnL_cfg − PnL_real|` becomes
> a genuine measurement rather than the identity `g(naive) ≡ 0`. For each fill we additionally record
> the signed mid markout at +1 s and +10 s as a direct adverse-selection measure. Two accounting arms
> — the true-FIFO rule and the naive trade-through proxy — share one book, one decision clock and the
> same at-the-touch quote price, each gating on its own inventory and both run at zero latency, so the
> gap between them isolates the fill rule rather than any latency or inventory-gating artifact.
>
> *Honesty bounds, stated up front.* Level-10 LOBSTER is incomplete: orders resting deeper than the
> tenth level carry no submission message, and the opening snapshot is an anonymous per-level
> aggregate. Shares ahead of the maker that cannot be attributed to an observed order id are therefore
> anonymous, and any fill whose ahead-shares were not fully observed is flagged out-of-window. We
> report `PnL_real` over all fills and over in-window fills only, and take the in-window value as the
> headline because contaminated fills are optimistic (under-counted shares ahead cause the maker to
> fill too early). The in-window subset is itself selection-biased toward small-queue states — the
> fills with the most real depth ahead are the most likely to include an anonymous share and be
> excluded — so a small in-window `g(naive)` indicates low statistical power, not a return of
> degeneracy; we state this explicitly rather than let a clean-sample null be misread. `PnL_real` is a
> zero-latency estimate (optimistic on queue entry, pessimistic on fill timing; net sign reported, not
> assumed). As a data-quality diagnostic we report the count of executions that hit an observed order
> not at the reconstructed front — a consequence of the level-10 window, not a PnL error, as the fill
> rule depends on the shares-ahead counters and not on this ordering. Finally, the naive arm is
> validated by a byte-exact reproduction of the independent equity backtest's naive PnL, a
> deterministic regression invariant on the shared book/clock/fee machinery.

> **Draft prose (v2, 2026-12-11 — the three-way anchor result; FIG-11):**
> We now add the calibrated fill model as a third arm and ask the question the whole L3 detour is for:
> does adding a realism component move the backtest *closer* to the truth? The at-the-touch maker is
> run under three fill rules on one shared book, clock and quote, at zero latency — **naive**
> trade-through, **+fill** (the calibrated probabilistic model), and the **true-FIFO** ground truth —
> and we report `g(cfg) = |PnL_cfg − PnL_real|` against the in-window headline. To avoid a target
> mismatch the fill model is calibrated with the *same* true-FIFO rule that defines `PnL_real`: the
> engine emits, at every decision step, the at-touch quote's realized fill outcome and its queue
> fraction, and an isotonic `P(fill | queue_fraction)` is fit on these labels. Calibration and
> evaluation are time-disjoint — the model is fit on the **morning** session (to 12:45) and the three
> arms are compared out-of-sample on the **afternoon** — and only in-window (fully observed) labels
> are used. Confidence intervals are a block bootstrap over fifteen-minute afternoon blocks of the
> running mark-to-market equity increments (fills are serially correlated, so block rather than i.i.d.
> resampling), nested with the `+fill` arm's fill-draw seed.
>
> On AAPL 2012-06-21, the naive proxy predicts an afternoon PnL of **−\$7{,}232**, the true FIFO queue
> gives **+\$719** (in-window headline; −\$1{,}884 over all fills), and the calibrated model gives
> **+\$3{,}003** (mean over 32 seeds, seed s.d. \$1{,}762). The gap to ground truth therefore falls
> from **g(naive) = \$7{,}950** (95% block-bootstrap CI [\$4.0k, \$12.1k]) to **g(+fill) = \$2{,}284**
> ([\$0.1k, \$7.6k]): the fill model **closes the gap**, with a block-bootstrap probability of
> **0.98** that `g(+fill) < g(naive)`. The mechanism is explicit in the fill counts — the naive proxy
> books **2{,}425** afternoon fills to the true queue's **175** (a 14× over-fill from assuming
> front-of-queue), the calibrated arm **57** — and in the markout panel, where naive fills are more
> adversely selected than the true-queue fills at both +1 s and +10 s. This is the first result in the
> project to measure, against an independent ground truth, a realism component *reducing* backtest
> error rather than merely *moving* PnL.
>
> *We report the regime that occurred and do not overclaim it.* The result is a single equity day; the
> `+fill` confidence interval is wide and its lower edge sits near zero, so the direction is clear but
> the magnitude is weakly identified — exactly the low-power situation the in-window selection bias
> predicts, not evidence against the effect. Had `g(+fill) ≥ g(naive)` we would have reported that
> straight: the sensitivity decomposition (§5) and the L2 no-go (§4) are the paper's load-bearing
> contributions and stand regardless of which way this single-day anchor falls. A multi-day,
> full-depth (Databento MBO) replication is the natural next step (§7).

## 7. Limitations, Reproducibility & Conclusion ◑ — *Step 6 (2026-12-15)*

> **Draft prose (v1, 2026-12-15):**

**Limitations.** We are deliberately loud about the study's boundaries, because a reviewer trusts a
paper that states them first. The sensitivity decomposition of §5 is validated on a single
instrument (BTCUSDT perpetual futures), a single venue, and level-2 data, on which — as §4 proves —
a fill model cannot be validated against an independent ground truth at all; what §5 measures is the
*signed PnL correction* each assumption applies and whether it replicates on a held-out day, not a
closing of the reality gap. The L3 anchor of §6 is one equity day (NASDAQ AAPL, 2012-06-21)
reconstructed from level-10 LOBSTER data, whose depth truncation we convert into an explicit
in-window completeness bound rather than ignore.

The anchor result carries three specific bounds. First, the `+fill` model is calibrated at the
strategy's *operating point*: the at-the-touch maker lives at queue fraction ≈ [0.5, 1.0], so the
fitted curve is supported there and flat-clipped elsewhere — correct for the regime this strategy
queries, but a strategy that rests deeper would need a wider-support fit. Second, the confidence
intervals come from a block bootstrap over fifteen-minute equity-increment blocks; with roughly
thirteen afternoon blocks they are wide, and we report them at that width rather than narrow them by
an i.i.d. assumption the serially-correlated fills would violate. Third, the gap-closing direction
holds for *this* day and strategy; the magnitude is weakly identified (the `+fill` CI lower edge
sits near zero), exactly the low-power regime the in-window selection bias predicts. A multi-day,
full-depth **Databento MBO** replication — true `order_id` on every fill, a full-depth opening
snapshot, and held-out days — is the planned confirmation (P6.3) and the single place where the
project's $0 data budget would need to be relaxed.

The shipped fill model itself conditions on side and queue fraction only, at a single one-second
horizon applied as a memoryless hazard. Conditioning the fill surface on richer market state
(spread, short-horizon volatility, order-flow imbalance) and using the full multi-horizon curve set
— for instance the survival-analysis approach of Arroyo et al. (arXiv:2306.05479) — is a natural
extension; the labeling pipeline already records the data needed to fit it.

**Reproducibility.** Every number and figure regenerates from free data with the committed code.
The Rust core builds and self-checks with `cd core && cargo test && cargo build --release` (39
tests, including a byte-exact regression pinning the naive L3 arm to the independent equity
backtest). The sensitivity table (TAB-1) and waterfall (FIG-9) come from the 100-seed ablation,
`make ablation` then `experiments/figures/p4_ablation_figs.py` (the seed sweep is ≈1.5–2 h; its
`results.parquet`/`results_dayB.parquet` are kept so plotting never re-runs it). The L3 anchor
(FIG-11) regenerates with the four-command chain `cargo build --release --bin true_fill` →
`scripts/p6_fill_calibrate_aapl.py` (morning, in-window, true-FIFO labels → isotonic
`P(fill | queue_fraction)`) → `scripts/p25_gen_fill_tables.py --emit-runtime data/aapl_fill_table.txt`
→ `experiments/figures/p6_l3_anchor.py` (afternoon out-of-sample, 32 seeds, fifteen-minute
equity-increment block bootstrap, N_boot = 5000). The preprint PDF is `make paper` (pandoc +
tectonic). Data provenance: BTCUSDT L2+trades are free first-of-month Tardis.dev CSVs converted by
`scripts/p0_convert.py`; the equity anchor is the free LOBSTER sample for AAPL 2012-06-21, converted
by `scripts/p6_lobster_convert.py` (the intermediate `.npz` is gitignored but regenerable — command
in JOURNAL Entry 23). Stochastic components are seeded deterministically with a `xorshift64*`
generator; the `+fill` seed sweep uses spaced-odd seeds `2i+1` to avoid a known `|1` collision in
that generator. Software: Rust/cargo, Python 3.12 (uv), polars, scikit-learn 1.9.1, scipy,
matplotlib, numba; pandoc and tectonic for the PDF. Hardware target is an 8 GB Apple M2; nothing
here requires a GPU (the appendix generative model trains on free-tier cloud GPUs).

**Conclusion.** We have presented an open, independently-ablatable LOB simulator and used it for
four results: a strategy-dependent decomposition of *which* backtest assumption moves *which*
strategy's PnL and by how much (§5); a named level-2 no-go result showing that a fill model's PnL
effect is *unvalidatable* on L2 because the only PnL ground truth is byte-identical to the naive
baseline (§4); one properly reconstructed level-3 equity anchor on which a calibrated fill model
measurably *reduces* backtest error against true order-ID FIFO ground truth, closing
`g(naive) = $7{,}950` to `g(+fill) = $2{,}284` with block-bootstrap probability 0.98 (§6); and a
reproducible, zero-cost pipeline that produces all of the above. The central practical message is
that a backtest's realism budget should be spent where the strategy actually interacts with the
book — on the fill/queue model for makers, on impact for takers — and that where an independent
ground truth exists, spending it there is measurably worth it.

---

## Writing protocol (mirrors CLAUDE.md)
After each project phase step, the matching paper section gets its first-draft prose **in the
same session** as the journal entry. Journal = teaching voice; paper = academic voice. Same
facts, two registers — writing both back-to-back is deliberate practice for the user in
academic writing.
