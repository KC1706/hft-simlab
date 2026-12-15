//! P6.2 pt 2 — **true order-ID FIFO fills**: the independent `PnL_real` that escapes the L2 no-go.
//!
//! On crypto L2 the sim-to-real gap is degenerate — `PnL_real` had to be *defined* as the naive-fill
//! proxy, so `g(naive) = 0` by construction (JOURNAL Entry 19, DRAFT §4). The only escape is an
//! *independent* ground truth: the **true queue position** of a passive order, which exists only at
//! L3. NASDAQ LOBSTER gives it — every message carries the `order_id` of the resting order it affects
//! (submit/cancel/delete/execute) plus that order's own size (`fval`). Replaying those messages as a
//! per-order FIFO book lets us place a virtual at-the-touch maker, watch the *real* shares ahead of it
//! drain, and fill it only when they are gone — a `PnL_real` that is *measured*, not defined.
//!
//! Two arms share one book + clock + quote sequence so `g(naive) = |PnL_naive − PnL_real|` isolates the
//! fill rule alone (not latency, not divergent inventory gating):
//!   - REAL  — true-FIFO: fill after the snapshot shares-ahead are consumed, with partial fills.
//!   - NAIVE — trade-through: a real print at/through our quote fills us (the L2 proxy).
//!
//! Honesty (the paper stakes its integrity on it, post-Entry-19): level-10 LOBSTER has *silent-entry*
//! orders (resting deeper than level 10 → no submit message) and an anonymous seed snapshot, so some
//! queue-ahead shares have no `order_id`. A fill whose ahead-shares were not fully observed is flagged
//! `in_window = false`; those fills are *optimistic* (ahead under-counted → we fill too early), so the
//! headline is the in-window number. `PnL_real` is a zero-latency estimate (fill strictly after the
//! observed shares ahead are consumed). Theory: price-time priority / FIFO precedence
//! (Harris *Trading & Exchanges*, order precedence; Bouchaud queue dynamics); adverse-selection via
//! post-fill markout. The fill-probability *estimation* of arXiv 2403.02572 is exactly what this
//! replaces with ground truth.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::book::{L2Book, Side};
use crate::events::{
    Event, BUY_EVENT, DEPTH_BBO_EVENT, DEPTH_CLEAR_EVENT, DEPTH_EVENT, DEPTH_SNAPSHOT_EVENT,
    LOCAL_EVENT, SELL_EVENT, TRADE_EVENT,
};
use crate::fill::{CalibratedFillModel, FillCriterion, Horizon};

/// Inline xorshift64* — copied from `core/src/bin/backtest.rs` so the `+fill` arm here draws fills
/// from the **same** generator the P4 equity backtest uses, making its mechanics identical.
struct Xor64(u64);
impl Xor64 {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next_f64(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Convert a 1 s cumulative fill probability into a scheduled fill instant from `active_ts` via the
/// memoryless (exponential) hazard with the matching 1 s mass — identical to `backtest.rs`.
fn schedule_fill_time(active_ts: i64, p_1s: f64, rng: &mut Xor64) -> i64 {
    if p_1s <= 0.0 {
        return i64::MAX;
    }
    let lambda = -(1.0 - p_1s.min(0.999999)).ln();
    let u = rng.next_f64().min(1.0 - 1e-12);
    let dt_s = -(1.0 - u).ln() / lambda;
    let dt_ns = (dt_s * NS_PER_S as f64).min(i64::MAX as f64) as i64;
    active_ts.saturating_add(dt_ns)
}

const NS_PER_S: i64 = 1_000_000_000;
const EPS: f64 = 1e-9;

// LOBSTER message type codes, carried verbatim in `ival` by scripts/p6_lobster_convert.py.
const IVAL_SEED: i64 = 0; // our seed-snapshot marker (aggregate only, no order ids)
const IVAL_SUBMIT: i64 = 1;
const IVAL_CANCEL: i64 = 2; // partial cancel
const IVAL_DELETE: i64 = 3; // full delete
const IVAL_EXEC: i64 = 4; // visible execution
const IVAL_HIDDEN: i64 = 5; // hidden execution (no visible-book change)

/// Which fill rule produced a record.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule {
    Real,
    Naive,
    /// Calibrated probabilistic fill: P(fill | queue_frac), Step-5 `+fill` arm.
    Fill,
}
impl Rule {
    pub fn as_str(self) -> &'static str {
        match self {
            Rule::Real => "real",
            Rule::Naive => "naive",
            Rule::Fill => "fill",
        }
    }
}

/// Run configuration. Use [`Config::equity`] for the clean zero-latency comparison, or
/// [`Config::equity_match_backtest`] for the deterministic regression cross-check against
/// `backtest --instrument equity`.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub grid_ns: i64,
    /// Book price tick (LOBSTER: 1.0 — each integer price is its own tick).
    pub book_tick_size: f64,
    pub lot: f64,
    pub max_pos: f64,
    /// Maker fee in price units per share; negative = rebate (equity: −20 = +$0.0020/sh).
    pub maker_fee_per_share: f64,
    /// Divide cash/PnL by this to report in the quote currency (equity: 1e4).
    pub price_scale: f64,
    /// Entry latency added to the grid time to get a quote's `active_ts`.
    pub latency_ns: i64,
    /// Regression mode: run ONLY the naive arm, gate it on its own position, with `latency_ns`
    /// matching backtest — so its PnL is byte-identical to the backtest equity naive row.
    pub naive_only: bool,
    /// Quoting window [start, end) in ns-since-midnight: quotes are only PLACED while the grid time
    /// is inside it (the book still reconstructs from the full stream, so the queue is warmed). The
    /// default spans all time, so the committed Entry-24 run is unchanged. Step 5 sets the afternoon.
    pub window_start: i64,
    pub window_end: i64,
}
impl Config {
    /// Clean comparison preset: EQUITY mechanics, **zero latency** on both arms.
    pub fn equity(grid_ns: i64) -> Self {
        Self {
            grid_ns,
            book_tick_size: 1.0,
            lot: 100.0,
            max_pos: 1000.0,
            maker_fee_per_share: -20.0,
            price_scale: 10_000.0,
            latency_ns: 0,
            naive_only: false,
            window_start: i64::MIN,
            window_end: i64::MAX,
        }
    }
    /// Regression preset: reproduce backtest's equity naive path exactly (10 ms latency, naive-only).
    pub fn equity_match_backtest(grid_ns: i64) -> Self {
        Self {
            latency_ns: 10_000_000,
            naive_only: true,
            ..Self::equity(grid_ns)
        }
    }
}

/// One fill, for the per-fill parquet Step 5 consumes. Naive fills leave `shares_ahead_at_place`
/// NaN and `in_window` None.
#[derive(Clone, Copy, Debug)]
pub struct FillRecord {
    pub rule: Rule,
    pub ts: i64,
    pub side: Side,
    pub tick: i64,
    pub px: f64,
    pub shares: f64,
    pub mid_at_fill: f64,
    pub markout_1s: Option<f64>,
    pub markout_10s: Option<f64>,
    pub shares_ahead_at_place: f64,
    pub in_window: Option<bool>,
}

/// End-of-run scalars (also derivable in Python from the per-fill stream).
#[derive(Clone, Copy, Debug)]
pub struct Summary {
    pub pnl_real_all: f64,
    pub pnl_real_inwindow: f64,
    pub pnl_naive: f64,
    /// Calibrated `+fill` arm PnL (NaN when no fill model is loaded).
    pub pnl_fill: f64,
    pub n_fills_real: u64,
    pub n_fills_naive: u64,
    pub n_fills_fill: u64,
    pub filled_shares_real: f64,
    pub in_window_frac: f64,
    pub mean_markout_1s: f64,
    pub mean_markout_10s: f64,
    pub fifo_violations: u64,
}

/// A real resting order observed in the LOBSTER stream. Its level is the `level_queue` key it sits
/// in, so only the remaining size is kept here.
struct RestingOrder {
    remaining: f64,
}

/// Our virtual at-the-touch quote on one side for the REAL (true-FIFO) arm. Which side it is is
/// encoded by whether it lives in `Driver::real_bid` or `Driver::real_ask`.
struct Quote {
    tick: i64,
    px: f64,
    active_ts: i64,
    /// Grid time this quote was placed (= active_ts − latency); the label's `ts_placed`.
    placed_ts: i64,
    shares_ahead: f64,
    shares_ahead_at_place: f64,
    /// Resting depth at our price at placement (= shares_ahead_at_place); the `+fill` queue_frac base.
    level_qty_at_place: f64,
    ahead_ids: HashSet<u64>,
    contaminated: bool,
    filled_real: f64,
}

/// Our at-the-touch quote for the NAIVE (trade-through) arm — a lightweight whole-lot order.
struct NaiveQuote {
    tick: i64,
    px: f64,
    active_ts: i64,
    filled: bool,
}

/// Our at-the-touch quote for the calibrated `+fill` arm. The fill model turns the queue fraction
/// into a `scheduled_ts`; if the quote survives (is not requoted away) to that instant, it fills a
/// whole lot — exactly the mechanics of `backtest.rs`'s equity `+fill` maker.
struct FillQuote {
    tick: i64,
    px: f64,
    active_ts: i64,
    scheduled_ts: i64,
    filled: bool,
}

/// One grid-step at-touch placement label under the true-FIFO rule, for the Step-5 fill-model
/// calibration (morning slice, in-window only). `filled` = did the real-arm quote get any fill
/// during its one-grid life. `queue_frac = level_qty / (level_qty + lot)` matches the backtest
/// `+fill` arm's queue fraction exactly, so the fitted P(fill|queue_frac) is queried consistently.
#[derive(Clone, Copy, Debug)]
pub struct LabelRecord {
    pub ts_placed: i64,
    pub side: Side,
    pub queue_frac: f64,
    pub shares_ahead: f64,
    pub level_qty: f64,
    pub filled: bool,
    pub in_window: bool,
}

#[inline]
fn level_key(tick: i64, side: Side) -> i64 {
    tick * 2 + if side == Side::Bid { 0 } else { 1 }
}

/// The replay driver: feed it events in order, then call [`Driver::finish`].
pub struct Driver {
    cfg: Config,
    book: L2Book,
    // per-order FIFO book (observed orders only)
    orders: HashMap<u64, RestingOrder>,
    level_queue: HashMap<i64, VecDeque<u64>>,
    fifo_violations: u64,
    // our quotes — independent per arm: each gates on its OWN inventory (the same strategy spec
    // realized under two fill truths), both quoting the same at-touch price from the same book.
    real_bid: Option<Quote>,
    real_ask: Option<Quote>,
    naive_bid: Option<NaiveQuote>,
    naive_ask: Option<NaiveQuote>,
    fill_bid: Option<FillQuote>,
    fill_ask: Option<FillQuote>,
    next_grid: i64,
    last_mid: f64,
    // accounting
    real_cash: f64,
    real_pos: f64,
    iw_cash: f64,
    iw_pos: f64,
    naive_cash: f64,
    naive_pos: f64,
    fill_cash: f64,
    fill_pos: f64,
    n_fills_real: u64,
    n_fills_naive: u64,
    n_fills_fill: u64,
    filled_shares_real: f64,
    n_inwindow_real: u64,
    // calibrated +fill arm (Step 5): None ⇒ arm off (committed Entry-24 run is unchanged).
    fill_model: Option<CalibratedFillModel>,
    rng: Xor64,
    // --emit-labels: collect per-grid-step at-touch FIFO fill labels instead of running PnL arms.
    emit_labels: bool,
    labels: Vec<LabelRecord>,
    // outputs
    fills: Vec<FillRecord>,
    // markout clocks (fill index, deadline ns, mid at fill, sign)
    mk1: VecDeque<(usize, i64, f64, f64)>,
    mk10: VecDeque<(usize, i64, f64, f64)>,
    // --trace-quote: hand-trace instrument (string-only; never affects the numbers)
    trace: bool,
    trace_done: bool,
    trace_buf_bid: Vec<String>,
    trace_buf_ask: Vec<String>,
}

impl Driver {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            // Same book params as backtest's EQUITY preset: integer-price ticks, equity lot size —
            // so sub-lot levels round out identically and best bid/ask match backtest.
            book: L2Book::new(cfg.book_tick_size, cfg.lot),
            orders: HashMap::new(),
            level_queue: HashMap::new(),
            fifo_violations: 0,
            real_bid: None,
            real_ask: None,
            naive_bid: None,
            naive_ask: None,
            fill_bid: None,
            fill_ask: None,
            next_grid: i64::MIN,
            last_mid: f64::NAN,
            real_cash: 0.0,
            real_pos: 0.0,
            iw_cash: 0.0,
            iw_pos: 0.0,
            naive_cash: 0.0,
            naive_pos: 0.0,
            fill_cash: 0.0,
            fill_pos: 0.0,
            n_fills_real: 0,
            n_fills_naive: 0,
            n_fills_fill: 0,
            filled_shares_real: 0.0,
            n_inwindow_real: 0,
            fill_model: None,
            rng: Xor64::new(0x9E37_79B9_7F4A_7C15),
            emit_labels: false,
            labels: Vec::new(),
            fills: Vec::new(),
            mk1: VecDeque::new(),
            mk10: VecDeque::new(),
            trace: false,
            trace_done: false,
            trace_buf_bid: Vec::new(),
            trace_buf_ask: Vec::new(),
        }
    }

    pub fn fills(&self) -> &[FillRecord] {
        &self.fills
    }

    pub fn fifo_violations(&self) -> u64 {
        self.fifo_violations
    }

    /// Enable the hand-trace: print the full queue-ahead lifecycle of the FIRST in-window real fill
    /// to stderr (seconds-since-midnight, matching the LOBSTER message CSV), then stop tracing.
    pub fn set_trace(&mut self, on: bool) {
        self.trace = on;
    }

    /// Enable the calibrated `+fill` arm with a loaded fill table and a per-run seed (so the
    /// exponential fill draws are reproducible and can be bootstrapped across seeds).
    pub fn set_fill_model(&mut self, model: CalibratedFillModel, seed: u64) {
        self.fill_model = Some(model);
        self.rng = Xor64::new(seed ^ 0x9E37_79B9_7F4A_7C15);
    }

    /// Collect per-grid-step at-touch FIFO fill labels (and suppress the PnL arms). Read with
    /// [`Driver::labels`] after [`Driver::finish`].
    pub fn set_emit_labels(&mut self, on: bool) {
        self.emit_labels = on;
    }

    pub fn labels(&self) -> &[LabelRecord] {
        &self.labels
    }

    /// Process one feed event. Mirrors backtest's loop order: grid requote (using the pre-event
    /// book) → apply event (+ fills) → update mid → resolve due markouts.
    pub fn process(&mut self, ev: &Event) {
        if ev.ev & LOCAL_EVENT == 0 {
            return;
        }
        let now = ev.local_ts;

        if self.next_grid == i64::MIN {
            self.next_grid = now.div_euclid(self.cfg.grid_ns) * self.cfg.grid_ns + self.cfg.grid_ns;
        }
        while now > self.next_grid {
            self.requote(self.next_grid);
            self.next_grid += self.cfg.grid_ns;
        }

        match ev.kind() {
            DEPTH_EVENT => {
                let side = if ev.ev & BUY_EVENT != 0 { Side::Bid } else { Side::Ask };
                self.book.set_level(side, ev.px, ev.qty, now);
                if !self.cfg.naive_only {
                    self.on_depth_ival(ev, now);
                }
            }
            DEPTH_SNAPSHOT_EVENT | DEPTH_BBO_EVENT => {
                let side = if ev.ev & BUY_EVENT != 0 { Side::Bid } else { Side::Ask };
                self.book.set_level(side, ev.px, ev.qty, now);
            }
            DEPTH_CLEAR_EVENT => {
                let has_buy = ev.ev & BUY_EVENT != 0;
                let has_sell = ev.ev & SELL_EVENT != 0;
                match (has_buy, has_sell) {
                    (true, false) => self.book.clear_side(Side::Bid, Some(ev.px)),
                    (false, true) => self.book.clear_side(Side::Ask, Some(ev.px)),
                    _ => self.book.clear_all(),
                }
            }
            TRADE_EVENT => {
                let is_buy = ev.ev & BUY_EVENT != 0;
                self.on_trade(now, is_buy, ev.px);
            }
            _ => {}
        }

        if let Some(m) = self.book.mid() {
            self.last_mid = m;
        }
        self.check_fill_arm(now);
        self.resolve_markouts(now);
    }

    /// +FILL arm: a scheduled fill triggers once its instant arrives and the quote is still live.
    fn check_fill_arm(&mut self, now: i64) {
        if self.fill_model.is_none() {
            return;
        }
        for side in [Side::Bid, Side::Ask] {
            let hit = {
                let q = match side {
                    Side::Bid => self.fill_bid.as_ref(),
                    Side::Ask => self.fill_ask.as_ref(),
                };
                matches!(q, Some(q) if !q.filled && now >= q.active_ts && now >= q.scheduled_ts)
            };
            if hit {
                let (t, p) = {
                    let q = match side {
                        Side::Bid => self.fill_bid.as_mut().unwrap(),
                        Side::Ask => self.fill_ask.as_mut().unwrap(),
                    };
                    q.filled = true;
                    (q.tick, q.px)
                };
                self.fill_fill(side, t, p, now);
            }
        }
    }

    /// Finalize: mark remaining inventory at the last mid and return the summary. Unresolved
    /// markouts stay `None` (serialized as NaN).
    pub fn finish(&mut self) -> Summary {
        // Flush the final grid's outstanding real quotes as labels (no requote follows them).
        if self.emit_labels {
            self.emit_label(Side::Bid);
            self.emit_label(Side::Ask);
        }
        let m = self.last_mid;
        let scale = self.cfg.price_scale;
        let (mut s1, mut n1, mut s10, mut n10) = (0.0, 0u64, 0.0, 0u64);
        for f in &self.fills {
            if let Some(v) = f.markout_1s {
                s1 += v;
                n1 += 1;
            }
            if let Some(v) = f.markout_10s {
                s10 += v;
                n10 += 1;
            }
        }
        Summary {
            pnl_real_all: (self.real_cash + self.real_pos * m) / scale,
            pnl_real_inwindow: (self.iw_cash + self.iw_pos * m) / scale,
            pnl_naive: (self.naive_cash + self.naive_pos * m) / scale,
            pnl_fill: if self.fill_model.is_some() {
                (self.fill_cash + self.fill_pos * m) / scale
            } else {
                f64::NAN
            },
            n_fills_real: self.n_fills_real,
            n_fills_naive: self.n_fills_naive,
            n_fills_fill: self.n_fills_fill,
            filled_shares_real: self.filled_shares_real,
            in_window_frac: if self.n_fills_real == 0 {
                f64::NAN
            } else {
                self.n_inwindow_real as f64 / self.n_fills_real as f64
            },
            mean_markout_1s: if n1 == 0 { f64::NAN } else { s1 / n1 as f64 },
            mean_markout_10s: if n10 == 0 { f64::NAN } else { s10 / n10 as f64 },
            fifo_violations: self.fifo_violations,
        }
    }

    // --- quoting -----------------------------------------------------------------------------

    fn requote(&mut self, grid_now: i64) {
        // Step 5: record the OUTGOING real quotes (one grid-step life) as FIFO fill labels, before
        // they are replaced below. A quote that got any fill during its life is labeled filled.
        if self.emit_labels {
            self.emit_label(Side::Bid);
            self.emit_label(Side::Ask);
        }
        if self.trace && !self.trace_done {
            // a new quote lifecycle begins — drop the old (unfilled) lifecycle's trace.
            self.trace_buf_bid.clear();
            self.trace_buf_ask.clear();
        }
        let in_window = grid_now >= self.cfg.window_start && grid_now < self.cfg.window_end;
        let active_ts = grid_now + self.cfg.latency_ns;
        let bid_px = self.book.best_bid().map(|l| l.px).filter(|p| p.is_finite() && *p > 0.0);
        let ask_px = self.book.best_ask().map(|l| l.px).filter(|p| p.is_finite() && *p > 0.0);

        // NAIVE arm — gated on its own inventory. Off in label mode; placed only inside the window.
        self.naive_bid = None;
        self.naive_ask = None;
        if !self.emit_labels && in_window {
            if self.naive_pos < self.cfg.max_pos {
                if let Some(px) = bid_px {
                    self.naive_bid = Some(NaiveQuote { tick: self.book.px_to_tick(px), px, active_ts, filled: false });
                }
            }
            if self.naive_pos > -self.cfg.max_pos {
                if let Some(px) = ask_px {
                    self.naive_ask = Some(NaiveQuote { tick: self.book.px_to_tick(px), px, active_ts, filled: false });
                }
            }
        }

        // +FILL arm — calibrated probabilistic fills (only when a model is loaded). Same inventory
        // gate, same at-touch price, same queue_frac = depth/(depth+lot) as backtest.rs.
        self.fill_bid = None;
        self.fill_ask = None;
        if !self.emit_labels && in_window && self.fill_model.is_some() {
            if self.fill_pos < self.cfg.max_pos {
                if let Some(px) = bid_px {
                    self.fill_bid = Some(self.make_fill_quote(Side::Bid, px, active_ts));
                }
            }
            if self.fill_pos > -self.cfg.max_pos {
                if let Some(px) = ask_px {
                    self.fill_ask = Some(self.make_fill_quote(Side::Ask, px, active_ts));
                }
            }
        }

        // REAL arm — gated on its own inventory (skipped in the backtest-cross-check mode). Runs in
        // label mode (it is what the labels are OF); placed only inside the window.
        self.real_bid = None;
        self.real_ask = None;
        if !self.cfg.naive_only && in_window {
            if self.real_pos < self.cfg.max_pos {
                if let Some(px) = bid_px {
                    self.real_bid = Some(self.make_quote(Side::Bid, px, active_ts, grid_now));
                }
            }
            if self.real_pos > -self.cfg.max_pos {
                if let Some(px) = ask_px {
                    self.real_ask = Some(self.make_quote(Side::Ask, px, active_ts, grid_now));
                }
            }
        }
    }

    /// Log the outgoing real quote on `side` as a fill label (filled = it got any fill this life).
    fn emit_label(&mut self, side: Side) {
        let q = match side {
            Side::Bid => self.real_bid.as_ref(),
            Side::Ask => self.real_ask.as_ref(),
        };
        if let Some(q) = q {
            let lot = self.cfg.lot;
            let level_qty = q.level_qty_at_place;
            let queue_frac = if level_qty + lot > 0.0 { level_qty / (level_qty + lot) } else { 0.0 };
            self.labels.push(LabelRecord {
                ts_placed: q.placed_ts,
                side,
                queue_frac,
                shares_ahead: q.shares_ahead_at_place,
                level_qty,
                filled: q.filled_real > EPS,
                in_window: !q.contaminated,
            });
        }
    }

    /// Build a `+fill` quote: look up P(fill within 1 s | queue_frac) and schedule its fill instant.
    fn make_fill_quote(&mut self, side: Side, px: f64, active_ts: i64) -> FillQuote {
        let tick = self.book.px_to_tick(px);
        let depth = self.book.qty_at_tick(side, tick);
        // ~1 behind real depth (back of queue), 0 if the level is empty — identical to backtest.rs.
        let queue_frac = depth / (depth + self.cfg.lot);
        let p1 = self
            .fill_model
            .as_ref()
            .unwrap()
            .p_fill(side, FillCriterion::Any, Horizon::S1, queue_frac);
        let scheduled_ts = schedule_fill_time(active_ts, p1, &mut self.rng);
        FillQuote { tick, px, active_ts, scheduled_ts, filled: false }
    }

    fn make_quote(&self, side: Side, px: f64, active_ts: i64, grid_now: i64) -> Quote {
        let tick = self.book.px_to_tick(px);
        let shares_ahead = self.book.qty_at_tick(side, tick);
        let key = level_key(tick, side);
        let (ahead_ids, observed): (HashSet<u64>, f64) = match self.level_queue.get(&key) {
            Some(q) => {
                let ids: HashSet<u64> = q.iter().copied().collect();
                let obs = q
                    .iter()
                    .filter_map(|id| self.orders.get(id))
                    .map(|o| o.remaining)
                    .sum();
                (ids, obs)
            }
            None => (HashSet::new(), 0.0),
        };
        // Any resting shares not covered by an observed order_id are anonymous (seed snapshot or a
        // silent-entry order deeper than level 10): the honest contamination flag.
        let contaminated = shares_ahead - observed > 0.5;
        Quote {
            tick,
            px,
            active_ts,
            placed_ts: grid_now,
            shares_ahead,
            shares_ahead_at_place: shares_ahead,
            level_qty_at_place: shares_ahead,
            ahead_ids,
            contaminated,
            filled_real: 0.0,
        }
    }

    // --- NAIVE arm: trade-through on the shared quotes ---------------------------------------

    fn on_trade(&mut self, now: i64, is_buy: bool, px: f64) {
        // A sell print (is_buy == false) can trade through our resting bid; a buy print, our ask.
        if !is_buy {
            let hit = matches!(&self.naive_bid, Some(q)
                if !q.filled && now >= q.active_ts && px <= q.px);
            if hit {
                let (t, p) = {
                    let q = self.naive_bid.as_mut().unwrap();
                    q.filled = true;
                    (q.tick, q.px)
                };
                self.fill_naive(Side::Bid, t, p, now);
            }
        } else {
            let hit = matches!(&self.naive_ask, Some(q)
                if !q.filled && now >= q.active_ts && px >= q.px);
            if hit {
                let (t, p) = {
                    let q = self.naive_ask.as_mut().unwrap();
                    q.filled = true;
                    (q.tick, q.px)
                };
                self.fill_naive(Side::Ask, t, p, now);
            }
        }
    }

    // --- REAL arm: per-order FIFO replay + queue-position fills -------------------------------

    fn on_depth_ival(&mut self, ev: &Event, now: i64) {
        let side = if ev.ev & BUY_EVENT != 0 { Side::Bid } else { Side::Ask };
        let tick = self.book.px_to_tick(ev.px);
        let key = level_key(tick, side);
        let id = ev.order_id;
        match ev.ival {
            IVAL_SUBMIT => {
                // A submission after our placement joins BEHIND us — it never enters ahead_ids.
                self.orders.insert(id, RestingOrder { remaining: ev.fval });
                self.level_queue.entry(key).or_default().push_back(id);
            }
            IVAL_CANCEL | IVAL_DELETE | IVAL_EXEC => {
                let known = self.orders.contains_key(&id);
                let will_remove = known
                    && (ev.ival == IVAL_DELETE
                        || self.orders.get(&id).map(|o| o.remaining).unwrap_or(0.0) <= ev.fval + EPS);
                self.quote_consume(side, tick, id, ev.fval, ev.ival == IVAL_EXEC, known, will_remove, now);
                self.fifo_consume(key, id, ev.fval, ev.ival);
                if self.trace && !self.trace_done {
                    self.trace_consume(side, tick, ev.ival, id, ev.fval, now);
                }
            }
            // IVAL_SEED (handled as a snapshot elsewhere), IVAL_HIDDEN (no visible-book change), and
            // halts (ival 7, order_id 0): no per-order queue effect.
            IVAL_SEED | IVAL_HIDDEN => {}
            _ => {}
        }
    }

    /// Advance / fill our quote on this side in response to a consume event on one real order.
    #[allow(clippy::too_many_arguments)]
    fn quote_consume(
        &mut self,
        side: Side,
        tick: i64,
        id: u64,
        sz: f64,
        is_exec: bool,
        known: bool,
        will_remove: bool,
        now: i64,
    ) {
        let mut pending: Option<(Side, i64, f64, f64, bool, f64)> = None;
        {
            let q = match side {
                Side::Bid => self.real_bid.as_mut(),
                Side::Ask => self.real_ask.as_mut(),
            };
            let Some(q) = q else { return };
            if q.tick != tick || now < q.active_ts {
                return;
            }
            let is_ahead = q.ahead_ids.contains(&id);
            // Unknown order id (not observed, not ahead) = anonymous seed / silent-entry share.
            let is_anon = !known && !is_ahead;

            if q.shares_ahead > EPS {
                if is_ahead || is_anon {
                    let d = sz.min(q.shares_ahead);
                    q.shares_ahead -= d;
                    if is_anon {
                        q.contaminated = true;
                    }
                    if is_ahead && will_remove {
                        q.ahead_ids.remove(&id);
                    }
                }
                // A consume of an order submitted BEHIND us must not advance us — ignored.
            } else if is_exec {
                // We are at the front: this executed volume fills us (partial), up to our lot.
                let room = self.cfg.lot - q.filled_real;
                if room > EPS {
                    let f = sz.min(room);
                    q.filled_real += f;
                    pending = Some((side, tick, q.px, f, !q.contaminated, q.shares_ahead_at_place));
                }
            }
        }
        if let Some((s, t, p, f, in_window, sap)) = pending {
            self.fill_real(s, t, p, f, now, in_window, sap);
        }
    }

    /// Append one consume event to the active quote's trace buffer (if the quote is at this level).
    fn trace_consume(&mut self, side: Side, tick: i64, ival: i64, id: u64, sz: f64, now: i64) {
        let info = match side {
            Side::Bid => self.real_bid.as_ref(),
            Side::Ask => self.real_ask.as_ref(),
        }
        .filter(|q| q.tick == tick && now >= q.active_ts)
        .map(|q| (q.shares_ahead, q.filled_real));
        if let Some((sa, fr)) = info {
            let kind = match ival {
                IVAL_CANCEL => "cancel",
                IVAL_DELETE => "delete",
                IVAL_EXEC => "exec",
                _ => "?",
            };
            let line = format!(
                "  {:>14.9}s  {:<6} id={:<12} size={:>8.0}  -> shares_ahead={:>9.0}  filled={:>6.0}",
                now as f64 / NS_PER_S as f64,
                kind,
                id,
                sz,
                sa,
                fr
            );
            match side {
                Side::Bid => self.trace_buf_bid.push(line),
                Side::Ask => self.trace_buf_ask.push(line),
            }
        }
    }

    /// Maintain the per-order FIFO book (observed orders only).
    fn fifo_consume(&mut self, key: i64, id: u64, sz: f64, ival: i64) {
        if !self.orders.contains_key(&id) {
            return; // anonymous (seed / silent-entry): nothing to maintain
        }
        if ival == IVAL_EXEC {
            // Price-time priority: an execution should hit the front of the level. We COUNT departures
            // (never panic): with only the top-10 LOBSTER levels, an observed order can rest at our
            // reconstructed front without a terminating message in view, so an execution of an order
            // behind it reads as out-of-order. This is a reconstruction-incompleteness diagnostic
            // (cf. Entry 20), NOT a PnL error — fills use shares_ahead/ahead_ids, not this ordering.
            if self.level_queue.get(&key).and_then(|q| q.front()) != Some(&id) {
                self.fifo_violations += 1;
            }
        }
        let remove = if ival == IVAL_DELETE {
            true
        } else {
            let o = self.orders.get_mut(&id).unwrap();
            o.remaining -= sz;
            o.remaining <= EPS
        };
        if remove {
            self.orders.remove(&id);
            if let Some(q) = self.level_queue.get_mut(&key) {
                q.retain(|x| *x != id);
            }
        }
    }

    // --- fills + markout ---------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn fill_real(
        &mut self,
        side: Side,
        tick: i64,
        px: f64,
        shares: f64,
        now: i64,
        in_window: bool,
        sap: f64,
    ) {
        let (dp, dc) = if side == Side::Bid {
            (shares, -px * shares)
        } else {
            (-shares, px * shares)
        };
        let fee = self.cfg.maker_fee_per_share * shares;
        self.real_pos += dp;
        self.real_cash += dc - fee;
        if in_window {
            self.iw_pos += dp;
            self.iw_cash += dc - fee;
            self.n_inwindow_real += 1;
        }
        self.n_fills_real += 1;
        self.filled_shares_real += shares;
        self.push_fill(Rule::Real, side, tick, px, shares, now, sap, Some(in_window));

        if self.trace && !self.trace_done && in_window {
            let lines: Vec<String> = match side {
                Side::Bid => self.trace_buf_bid.clone(),
                Side::Ask => self.trace_buf_ask.clone(),
            };
            let s = if side == Side::Bid { "BID" } else { "ASK" };
            eprintln!("# ---- hand-trace: first in-window real fill ----");
            eprintln!(
                "# our {s} quote at tick {tick} (= LOBSTER price col); placement shares_ahead = {sap:.0}"
            );
            eprintln!("# consuming messages at this level (match against the message_10.csv rows at price {tick}):");
            for l in &lines {
                eprintln!("{l}");
            }
            eprintln!(
                "# => FILL at {:.9}s  shares={shares:.0}  px={px:.0}  (shares_ahead reached 0, in_window)",
                now as f64 / NS_PER_S as f64
            );
            self.trace_done = true;
        }
    }

    fn fill_naive(&mut self, side: Side, tick: i64, px: f64, now: i64) {
        let shares = self.cfg.lot;
        let (dp, dc) = if side == Side::Bid {
            (shares, -px * shares)
        } else {
            (-shares, px * shares)
        };
        let fee = self.cfg.maker_fee_per_share * shares;
        self.naive_pos += dp;
        self.naive_cash += dc - fee;
        self.n_fills_naive += 1;
        self.push_fill(Rule::Naive, side, tick, px, shares, now, f64::NAN, None);
    }

    fn fill_fill(&mut self, side: Side, tick: i64, px: f64, now: i64) {
        let shares = self.cfg.lot;
        let (dp, dc) = if side == Side::Bid {
            (shares, -px * shares)
        } else {
            (-shares, px * shares)
        };
        let fee = self.cfg.maker_fee_per_share * shares;
        self.fill_pos += dp;
        self.fill_cash += dc - fee;
        self.n_fills_fill += 1;
        self.push_fill(Rule::Fill, side, tick, px, shares, now, f64::NAN, None);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_fill(
        &mut self,
        rule: Rule,
        side: Side,
        tick: i64,
        px: f64,
        shares: f64,
        now: i64,
        sap: f64,
        in_window: Option<bool>,
    ) {
        let mid = self.book.mid().unwrap_or(self.last_mid);
        let idx = self.fills.len();
        self.fills.push(FillRecord {
            rule,
            ts: now,
            side,
            tick,
            px,
            shares,
            mid_at_fill: mid,
            markout_1s: None,
            markout_10s: None,
            shares_ahead_at_place: sap,
            in_window,
        });
        if mid.is_finite() {
            let sign = if side == Side::Bid { 1.0 } else { -1.0 };
            self.mk1.push_back((idx, now + NS_PER_S, mid, sign));
            self.mk10.push_back((idx, now + 10 * NS_PER_S, mid, sign));
        }
    }

    /// Resolve markouts whose horizon has elapsed, using the current mid (carried forward if the
    /// book is momentarily one-sided). Deadlines are monotonic in fill order, so FIFO draining works.
    fn resolve_markouts(&mut self, now: i64) {
        let mid = self.last_mid;
        if !mid.is_finite() {
            return;
        }
        while let Some(&(idx, deadline, mid_fill, sign)) = self.mk1.front() {
            if deadline > now {
                break;
            }
            self.fills[idx].markout_1s = Some((mid - mid_fill) * sign);
            self.mk1.pop_front();
        }
        while let Some(&(idx, deadline, mid_fill, sign)) = self.mk10.front() {
            if deadline > now {
                break;
            }
            self.fills[idx].markout_10s = Some((mid - mid_fill) * sign);
            self.mk10.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{BUY_EVENT, DEPTH_EVENT, DEPTH_SNAPSHOT_EVENT, EXCH_EVENT, LOCAL_EVENT, SELL_EVENT, TRADE_EVENT};

    fn cfg() -> Config {
        // lot 10 / max_pos 1000 keeps the gate out of the way; zero latency.
        Config { grid_ns: 1_000_000_000, book_tick_size: 1.0, lot: 10.0, max_pos: 1000.0,
                 maker_fee_per_share: 0.0, price_scale: 1.0, latency_ns: 0, naive_only: false,
                 window_start: i64::MIN, window_end: i64::MAX }
    }

    fn depth(ts: i64, side: Side, px: f64, qty: f64, ival: i64, oid: u64, fval: f64) -> Event {
        let sidebit = if side == Side::Bid { BUY_EVENT } else { SELL_EVENT };
        Event { ev: DEPTH_EVENT | sidebit | LOCAL_EVENT | EXCH_EVENT, exch_ts: ts, local_ts: ts,
                px, qty, order_id: oid, ival, fval }
    }
    fn snap(ts: i64, side: Side, px: f64, qty: f64) -> Event {
        let sidebit = if side == Side::Bid { BUY_EVENT } else { SELL_EVENT };
        Event { ev: DEPTH_SNAPSHOT_EVENT | sidebit | LOCAL_EVENT | EXCH_EVENT, exch_ts: ts, local_ts: ts,
                px, qty, order_id: 0, ival: IVAL_SEED, fval: 0.0 }
    }
    fn trade(ts: i64, aggressor_buy: bool, px: f64, qty: f64) -> Event {
        let sidebit = if aggressor_buy { BUY_EVENT } else { SELL_EVENT };
        Event { ev: TRADE_EVENT | sidebit | LOCAL_EVENT | EXCH_EVENT, exch_ts: ts, local_ts: ts,
                px, qty, order_id: 0, ival: IVAL_EXEC, fval: 0.0 }
    }

    /// A neutral buy print at 101 (between bid 100 and ask 102): advances the clock past the 1 s grid
    /// without hitting either of our quotes or touching the FIFO book.
    fn advance(d: &mut Driver) {
        d.process(&trade(1_500_000_000, true, 101.0, 1.0));
    }

    /// Two-sided book so mid() is defined; bid at 100 with `bid_qty`, ask at 102 with `ask_qty`.
    fn seed_two_sided(d: &mut Driver, ts: i64, bid_qty: f64, ask_qty: f64) {
        d.process(&snap(ts, Side::Bid, 100.0, bid_qty));
        d.process(&snap(ts, Side::Ask, 102.0, ask_qty));
    }

    #[test]
    fn front_of_queue_fills_after_ahead_drains() {
        let mut d = Driver::new(cfg());
        // observed order of 30 resting at the bid (fully observed → in_window true).
        d.process(&depth(0, Side::Bid, 100.0, 30.0, IVAL_SUBMIT, 1, 30.0));
        d.process(&depth(0, Side::Ask, 102.0, 50.0, IVAL_SUBMIT, 2, 50.0));
        advance(&mut d); // grid at 1e9 places our quotes; shares_ahead at the bid = 30.
        // drain the 30 ahead via the execution of order 1 (the front of the queue).
        d.process(&depth(1_600_000_000, Side::Bid, 100.0, 0.0, IVAL_EXEC, 1, 30.0));
        // now at the front: the next execution of 4 shares fills our quote partially.
        d.process(&depth(1_700_000_000, Side::Bid, 100.0, 0.0, IVAL_EXEC, 999, 4.0));
        let s = d.finish();
        assert_eq!(s.n_fills_real, 1, "one (partial) real fill");
        assert!((s.filled_shares_real - 4.0).abs() < 1e-9);
        assert_eq!(d.fills()[0].in_window, Some(true));
        assert_eq!(s.fifo_violations, 0);
    }

    #[test]
    fn cancel_behind_does_not_advance_but_cancel_ahead_does() {
        let mut d = Driver::new(cfg());
        d.process(&depth(0, Side::Bid, 100.0, 20.0, IVAL_SUBMIT, 1, 20.0)); // ahead
        d.process(&depth(0, Side::Ask, 102.0, 50.0, IVAL_SUBMIT, 2, 50.0));
        advance(&mut d); // places bid quote at 100, shares_ahead = 20, ahead_ids = {1}
        // a submission AFTER placement joins behind us:
        d.process(&depth(1_600_000_000, Side::Bid, 100.0, 25.0, IVAL_SUBMIT, 7, 5.0));
        // deleting the BEHIND order must not reduce shares_ahead:
        d.process(&depth(1_650_000_000, Side::Bid, 100.0, 20.0, IVAL_DELETE, 7, 5.0));
        let ahead_after_behind_cancel = d.real_bid.as_ref().unwrap().shares_ahead;
        assert!((ahead_after_behind_cancel - 20.0).abs() < 1e-9, "behind cancel moved us");
        // deleting the AHEAD order advances us to the front:
        d.process(&depth(1_700_000_000, Side::Bid, 100.0, 0.0, IVAL_DELETE, 1, 20.0));
        assert!(d.real_bid.as_ref().unwrap().shares_ahead <= EPS, "ahead cancel did not advance us");
    }

    #[test]
    fn anonymous_seed_marks_fill_not_in_window() {
        let mut d = Driver::new(cfg());
        // seed snapshot: 40 anonymous shares at the bid, no order ids.
        seed_two_sided(&mut d, 0, 40.0, 50.0);
        advance(&mut d); // shares_ahead = 40, all anonymous
        assert!(d.real_bid.as_ref().unwrap().contaminated, "seed shares should contaminate at placement");
        // drain the 40 anon via unknown-id executions, then fill us.
        d.process(&depth(1_600_000_000, Side::Bid, 100.0, 0.0, IVAL_EXEC, 999, 40.0)); // unknown id = anon
        d.process(&depth(1_700_000_000, Side::Bid, 100.0, 0.0, IVAL_EXEC, 998, 5.0));
        let s = d.finish();
        assert_eq!(s.n_fills_real, 1);
        assert_eq!(d.fills()[0].in_window, Some(false), "contaminated fill must be flagged");
        assert!(s.in_window_frac == 0.0);
    }

    #[test]
    fn partial_fills_accumulate_to_lot_then_stop() {
        let mut d = Driver::new(cfg()); // lot = 10
        d.process(&depth(0, Side::Ask, 102.0, 5.0, IVAL_SUBMIT, 1, 5.0)); // small ahead on the ASK
        d.process(&depth(0, Side::Bid, 100.0, 50.0, IVAL_SUBMIT, 2, 50.0));
        advance(&mut d); // ask quote at 102, shares_ahead = 5
        d.process(&depth(1_550_000_000, Side::Ask, 102.0, 0.0, IVAL_EXEC, 1, 5.0)); // drain the 5 ahead
        // now at front; three executions of 4 → fill 4, 4, then only 2 (cap at lot 10).
        d.process(&depth(1_600_000_000, Side::Ask, 102.0, 0.0, IVAL_EXEC, 901, 4.0));
        d.process(&depth(1_650_000_000, Side::Ask, 102.0, 0.0, IVAL_EXEC, 902, 4.0));
        d.process(&depth(1_700_000_000, Side::Ask, 102.0, 0.0, IVAL_EXEC, 903, 4.0));
        let s = d.finish();
        assert_eq!(s.n_fills_real, 3);
        assert!((s.filled_shares_real - 10.0).abs() < 1e-9, "must cap at lot");
    }

    #[test]
    fn naive_arm_fills_on_trade_through() {
        let mut d = Driver::new(cfg());
        seed_two_sided(&mut d, 0, 40.0, 50.0);
        advance(&mut d); // bid quote at 100
        // a sell print at 100 trades through our resting bid → naive fill of the whole lot.
        d.process(&trade(1_600_000_000, false, 100.0, 5.0));
        let s = d.finish();
        assert_eq!(s.n_fills_naive, 1);
        assert!((d.naive_pos - 10.0).abs() < 1e-9, "bought a lot of 10");
    }

    #[test]
    fn markout_resolves_with_later_mid() {
        let mut d = Driver::new(cfg());
        seed_two_sided(&mut d, 0, 40.0, 50.0); // mid = 101
        advance(&mut d);
        d.process(&trade(1_600_000_000, false, 100.0, 5.0)); // naive buy fill, mid 101
        // move the mid up (bid to 101, ask stays 102 → mid 101.5) and advance past 1 s and 10 s.
        d.process(&depth(3_000_000_000, Side::Bid, 101.0, 10.0, IVAL_SUBMIT, 5, 10.0));
        d.process(&depth(13_000_000_000, Side::Ask, 102.0, 10.0, IVAL_SUBMIT, 6, 10.0));
        d.finish();
        let f = &d.fills()[0];
        assert!(f.markout_1s.is_some() && f.markout_10s.is_some());
        // bought (sign +1), mid rose 101 → 101.5 → favorable (positive).
        assert!(f.markout_1s.unwrap() > 0.0);
    }

    #[test]
    fn seed_anon_clamps_and_no_underflow() {
        let mut d = Driver::new(cfg());
        seed_two_sided(&mut d, 0, 10.0, 50.0);
        advance(&mut d); // shares_ahead = 10 anon
        // over-drain with a 999-share anonymous execution: shares_ahead must clamp at 0, not go negative.
        d.process(&depth(1_600_000_000, Side::Bid, 100.0, 0.0, IVAL_EXEC, 777, 999.0));
        assert!(d.real_bid.as_ref().unwrap().shares_ahead >= 0.0);
        assert!(d.real_bid.as_ref().unwrap().shares_ahead <= EPS);
    }
}
