//! P2.5/P2.6 — Unified realism backtest with **event-level** fills.
//!
//! Runs the Phase-0 naive market maker through *our* book/replay with the three
//! calibrated realism layers wired in and individually toggleable, emitting the
//! ablation table that is the project's headline measurement:
//!
//!   { naive | +fill | +fill+latency | +fill+latency+impact }
//!
//! - **fill**    (P2.2): a resting quote does not fill on a grid boundary; it is given
//!                a continuous *fill time* `active_ts + Exp(λ)`, where λ is chosen so the
//!                probability of filling within 1 s equals the calibrated
//!                `P(fill | queue_frac)`. Naive fills instead match the real trade stream
//!                at event time (sell-trade ≤ bid / buy-trade ≥ ask).
//! - **latency** (P2.3): a (re)quote decided at T is not fillable until `active_ts =
//!                T + entry_latency`; since the fill time is measured from `active_ts`,
//!                higher/heavier-tailed latency pushes fills past the next requote and
//!                they are cancelled unfilled — so latency now has a measurable PnL effect
//!                (the P2.6 fix for Entry 9's grid-level null result).
//! - **impact**  (P2.4): each of our fills pushes a propagator impulse that shifts the
//!                mid the strategy quotes around (replay stops being a frozen movie).
//!
//! Modeling choices (limitations in docs/JOURNAL.md Entries 9–10): one resting order per
//! side; `queue_frac` is the resting-depth ratio at the quote price; the calibrated
//! hazard is exponential matched to the 1 s curve (memoryless approximation of the
//! isotonic horizon). Honest enough to rank the realism layers; Phase 4 refines further.
//!
//! Usage: backtest <file.npz> [--seed N] [--grid-ms N]

use std::env;

use lob_core::book::{L2Book, Side};
use lob_core::events::{
    BUY_EVENT, DEPTH_BBO_EVENT, DEPTH_CLEAR_EVENT, DEPTH_EVENT, DEPTH_SNAPSHOT_EVENT, LOCAL_EVENT,
    SELL_EVENT, TRADE_EVENT,
};
use lob_core::fill::{CalibratedFillModel, FillCriterion, Horizon};
use lob_core::impact::PropagatorKernel;
use lob_core::latency::{calibrated_race_latency, ConstantLatency, LatencyModel};
use lob_core::NpzEventReader;

const NS_PER_S: f64 = 1_000_000_000.0;

// Default strategy half-spread knob (ticks); overridable with --half-spread. Same default for
// both instruments — the MM's quoted width is a strategy choice, not an instrument property.
const HALF_SPREAD_TICKS: f64 = 60.0;

/// How a maker/taker fee is charged. `charge()` returns a signed cash *cost*: positive drains cash,
/// negative is a rebate credit (caller does `cash -= charge(...)`).
#[derive(Clone, Copy)]
enum Fee {
    /// Fraction of notional (crypto: 0.0002 = 2 bps).
    Rate(f64),
    /// Per-unit (per-share) amount in price units; negative = rebate (equity maker rebate).
    PerShare(f64),
}
impl Fee {
    #[inline]
    fn charge(&self, px: f64, qty: f64) -> f64 {
        match *self {
            Fee::Rate(r) => r * px * qty,
            Fee::PerShare(c) => c * qty,
        }
    }
}

/// Where a maker rests its quotes.
#[derive(Clone, Copy, PartialEq)]
enum QuoteMode {
    /// Quote mid ± half-spread ∓ inventory skew, rounded to `quote_tick` (crypto default).
    MidOffset,
    /// Join the touch: bid at best-bid, ask at best-ask (equity penny-wide markets).
    AtTouch,
}

/// Instrument-specific mechanics. Everything that used to be a crypto `const` lives here so the
/// same binary runs BTCUSDT (crypto) and NASDAQ AAPL/LOBSTER (equity) without a rebuild.
#[derive(Clone, Copy)]
struct Params {
    book_tick_size: f64, // -> L2Book::new; MUST be 1.0 for LOBSTER (each integer price = one tick)
    quote_tick: f64,     // strategy quoting granularity (mid-offset rounding + skew)
    lot_size: f64,       // order size (BTC for crypto; shares for equity)
    max_position: f64,
    skew_ticks: f64,
    price_scale: f64,    // divide cash/PnL by this to report in the quote currency (equity: 1e4)
    quote_mode: QuoteMode,
    maker_fee: Fee,
    taker_fee: Fee,
    naive_latency_ns: i64,
    currency: &'static str,
}

/// Crypto BTCUSDT preset — byte-identical to the pre-parameterization consts so the committed P4
/// ablation (results*.parquet) stays exactly reproducible.
const CRYPTO: Params = Params {
    book_tick_size: 0.1,
    quote_tick: 0.1,
    lot_size: 0.001,              // BTC
    max_position: 0.005,          // BTC
    skew_ticks: 10.0,
    price_scale: 1.0,
    quote_mode: QuoteMode::MidOffset,
    maker_fee: Fee::Rate(0.0002), // 2 bps, post-only (GTX)
    taker_fee: Fee::Rate(0.0004), // 4 bps, aggressive (OFI taker)
    naive_latency_ns: 10_000_000, // 10 ms constant baseline
    currency: "USDT",
};

/// NASDAQ equity preset (AAPL via LOBSTER, P6.2). Prices are LOBSTER integers (dollars × 10000):
/// a penny is 100, so price_scale = 10000 recovers dollars. Fees are the 2012 NASDAQ displayed-
/// liquidity schedule in those integer price units: maker +$0.0020/sh REBATE (−20), taker
/// −$0.0030/sh fee (+30). All overridable via CLI flags.
const EQUITY: Params = Params {
    book_tick_size: 1.0,          // each integer LOBSTER price is its own tick (matches converter)
    quote_tick: 100.0,            // a penny = $0.01 × 10000
    lot_size: 100.0,              // shares
    max_position: 1000.0,         // shares
    skew_ticks: 1.0,
    price_scale: 10_000.0,        // LOBSTER px is dollars × 10000
    quote_mode: QuoteMode::AtTouch,
    maker_fee: Fee::PerShare(-20.0), // +$0.0020/share rebate (credit)
    taker_fee: Fee::PerShare(30.0),  // −$0.0030/share fee
    naive_latency_ns: 10_000_000,
    currency: "USD",
};

// OFI-momentum taker (P4, a second ablation subject): cross the spread in the direction of the
// top-of-book volume imbalance when it exceeds a threshold. A TAKER always fills at the touch, so
// the calibrated queue fill-model is irrelevant to it (a deliberate contrast with the MM) — while
// market impact still applies. Latency-slippage is a v1 simplification: fills at decision-time touch.
const OFI_LEVELS: usize = 5;
const OFI_THRESHOLD: f64 = 0.15; // take when |imbalance − 0.5| exceeds this

#[derive(Clone, Copy, PartialEq)]
enum Strategy {
    Mm,       // fixed-offset skewed market maker (the P0/P2 subject)
    OfiTaker, // order-flow-imbalance momentum taker
    RlMm,     // learned market maker: a tiny policy picks (half-spread, skew) each grid step (P4.1)
}

const RL_SKEW_TICKS_BASE: f64 = 10.0; // must match SKEW_TICKS_BASE in experiments/rl/train_rl_mm.py

/// The tiny linear-softmax policy trained by `experiments/rl/train_rl_mm.py` and loaded here so the
/// learned strategy runs through the SAME realism stack as MM/OFI (the ablation stays comparable).
/// Features (must match the trainer exactly): [bias, imbalance-0.5, position/MAX, spread_z, ret*scale].
/// Decision is deterministic at eval (argmax); the policy only TRAINED stochastically. Zero extra
/// deps: the weights are a plain whitespace/newline text file (see trainer's `.txt` export).
struct Policy {
    n_features: usize,
    n_actions: usize,
    spread_mu: f64,
    spread_sd: f64,
    ret_scale: f64,
    actions: Vec<(f64, f64)>, // (half_spread_ticks, skew_mult)
    w: Vec<Vec<f64>>,         // n_actions x n_features
}

impl Policy {
    fn load(path: &str) -> Policy {
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read RL weights {path}: {e} — train them first: \
                .venv/bin/python experiments/rl/train_rl_mm.py --npz <dayA.npz>"));
        let mut toks = text.split_whitespace();
        let tag = toks.next().expect("empty weights file");
        assert_eq!(tag, "rl_mm_v1", "unexpected RL weights schema: {tag}");
        let mut next_f = || toks.next().expect("truncated weights file").parse::<f64>().unwrap();
        let n_features = next_f() as usize;
        let n_actions = next_f() as usize;
        let spread_mu = next_f();
        let spread_sd = next_f();
        let ret_scale = next_f();
        let actions: Vec<(f64, f64)> = (0..n_actions).map(|_| (next_f(), next_f())).collect();
        let w: Vec<Vec<f64>> = (0..n_actions)
            .map(|_| (0..n_features).map(|_| next_f()).collect())
            .collect();
        Policy { n_features, n_actions, spread_mu, spread_sd, ret_scale, actions, w }
    }

    /// Argmax action for a feature vector. Softmax's argmax == logits' argmax, so skip the exp.
    fn act(&self, f: &[f64]) -> (f64, f64) {
        debug_assert_eq!(f.len(), self.n_features);
        let (mut best, mut best_logit) = (0usize, f64::NEG_INFINITY);
        for a in 0..self.n_actions {
            let logit: f64 = self.w[a].iter().zip(f).map(|(wi, fi)| wi * fi).sum();
            if logit > best_logit {
                best_logit = logit;
                best = a;
            }
        }
        self.actions[best]
    }
}

/// One resting virtual order. `fill_time` is the scheduled calibrated fill instant
/// (`i64::MAX` = never / naive path); `active_ts` is when it becomes fillable.
#[derive(Clone, Copy)]
struct Order {
    px: f64,
    active_ts: i64,
    fill_time: i64,
}

#[derive(Clone, Copy)]
struct Config {
    name: &'static str,
    calibrated_fill: bool,
    calibrated_latency: bool,
    impact: bool,
}

#[derive(Default)]
struct Stats {
    fills: u64,
    buy_fills: u64,
    sell_fills: u64,
    fees: f64,
    final_equity: f64,
    final_position: f64,
    cancelled_unfilled: u64, // orders requoted away before their scheduled fill
}

/// Inline xorshift64* — same generator the rest of the crate uses.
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

/// Convert a 1 s cumulative fill probability into a scheduled fill instant measured from
/// `active_ts`, via the memoryless (exponential) hazard with the matching 1 s mass.
fn schedule_fill_time(active_ts: i64, p_1s: f64, rng: &mut Xor64) -> i64 {
    if p_1s <= 0.0 {
        return i64::MAX;
    }
    let lambda = -(1.0 - p_1s.min(0.999999)).ln(); // per second
    let u = rng.next_f64().min(1.0 - 1e-12);
    let dt_s = -(1.0 - u).ln() / lambda; // Exp(lambda) draw, seconds
    let dt_ns = (dt_s * NS_PER_S).min(i64::MAX as f64) as i64;
    active_ts.saturating_add(dt_ns)
}

struct Sim {
    cfg: Config,
    params: Params,
    strategy: Strategy,
    half_spread: f64, // strategy knob (ticks): the MM's quoted half-spread (P4 ablation subject)
    book: L2Book,
    fill_model: CalibratedFillModel,
    latency: Box<dyn LatencyModel>,
    kernel: PropagatorKernel,
    rng: Xor64,
    cash: f64,
    position: f64,
    bid: Option<Order>,
    ask: Option<Order>,
    stats: Stats,
    policy: Option<Policy>, // Some only for Strategy::RlMm
    rl_prev_mid: f64,       // previous grid-step mid, for the RL return feature (NaN until first)
}

impl Sim {
    fn fill_bid(&mut self, o: Order, at: i64) {
        let qty = self.params.lot_size;
        self.position += qty;
        self.cash -= o.px * qty;
        let fee = self.params.maker_fee.charge(o.px, qty); // negative = maker rebate credit
        self.cash -= fee;
        self.stats.fees += fee;
        self.stats.fills += 1;
        self.stats.buy_fills += 1;
        if self.cfg.impact {
            self.kernel.push(at, 1.0, qty);
        }
        self.bid = None;
    }

    fn fill_ask(&mut self, o: Order, at: i64) {
        let qty = self.params.lot_size;
        self.position -= qty;
        self.cash += o.px * qty;
        let fee = self.params.maker_fee.charge(o.px, qty); // negative = maker rebate credit
        self.cash -= fee;
        self.stats.fees += fee;
        self.stats.fills += 1;
        self.stats.sell_fills += 1;
        if self.cfg.impact {
            self.kernel.push(at, -1.0, qty);
        }
        self.ask = None;
    }

    /// OFI-momentum taker decision at grid time `now`: cross the spread toward the imbalance.
    fn ofi_decide(&mut self, now: i64) {
        let bids = self.book.top_n(Side::Bid, OFI_LEVELS);
        let asks = self.book.top_n(Side::Ask, OFI_LEVELS);
        let bid_vol: f64 = bids.iter().map(|l| l.qty).sum();
        let ask_vol: f64 = asks.iter().map(|l| l.qty).sum();
        let tot = bid_vol + ask_vol;
        if tot <= 0.0 {
            return;
        }
        let imb = bid_vol / tot; // > 0.5 = bid-heavy → momentum up → buy
        if imb > 0.5 + OFI_THRESHOLD && self.position < self.params.max_position {
            if let Some(a) = self.book.best_ask() {
                self.market_take(Side::Bid, a.px, now); // buy, lifting the ask
            }
        } else if imb < 0.5 - OFI_THRESHOLD && self.position > -self.params.max_position {
            if let Some(b) = self.book.best_bid() {
                self.market_take(Side::Ask, b.px, now); // sell, hitting the bid
            }
        }
    }

    /// A market order: fills immediately at the touch `px` (crossing the spread is the taker cost),
    /// pays the taker fee, and — like our maker fills — pushes a market-impact impulse. Under the
    /// impact config the fill price is shifted by the accumulated propagator so an aggressive taker
    /// pays for the price it has already moved (impact feeds back into its own fills).
    fn market_take(&mut self, take_side: Side, px: f64, now: i64) {
        let (qty_sign, dir) = if take_side == Side::Bid { (1.0, 1.0) } else { (-1.0, -1.0) };
        let qty = self.params.lot_size;
        let px = if self.cfg.impact {
            px + self.kernel.impact(now) * self.params.quote_tick
        } else {
            px
        };
        self.position += qty_sign * qty;
        self.cash -= qty_sign * px * qty;
        let fee = self.params.taker_fee.charge(px, qty);
        self.cash -= fee;
        self.stats.fees += fee;
        self.stats.fills += 1;
        if take_side == Side::Bid {
            self.stats.buy_fills += 1;
        } else {
            self.stats.sell_fills += 1;
        }
        if self.cfg.impact {
            self.kernel.push(now, dir, qty);
        }
    }

    /// Execute any calibrated fills whose scheduled instant has arrived by `now`.
    fn settle_scheduled(&mut self, now: i64) {
        if let Some(o) = self.bid {
            if o.fill_time <= now {
                self.fill_bid(o, o.fill_time);
            }
        }
        if let Some(o) = self.ask {
            if o.fill_time <= now {
                self.fill_ask(o, o.fill_time);
            }
        }
    }

    /// Naive event-level fill: a real trade trades through our active resting order.
    fn settle_naive_trade(&mut self, ts: i64, is_buy: bool, px: f64) {
        if !is_buy {
            if let Some(o) = self.bid {
                if ts >= o.active_ts && px <= o.px {
                    self.fill_bid(o, ts);
                }
            }
        } else if let Some(o) = self.ask {
            if ts >= o.active_ts && px >= o.px {
                self.fill_ask(o, ts);
            }
        }
    }

    /// RL-MM decision: build the (trainer-matched) feature vector from the book, pick
    /// (half-spread, skew-mult) with the frozen policy, then requote with those. The realism
    /// toggles (fill/latency/impact) are untouched — identical machinery to the parametric MM.
    fn rl_decide(&mut self, now: i64) {
        let Some(mid) = self.book.mid() else { return };
        let (bb, ba) = match (self.book.best_bid(), self.book.best_ask()) {
            (Some(b), Some(a)) => (b.px, a.px),
            _ => return,
        };
        let bids = self.book.top_n(Side::Bid, OFI_LEVELS);
        let asks = self.book.top_n(Side::Ask, OFI_LEVELS);
        let bvol: f64 = bids.iter().map(|l| l.qty).sum();
        let avol: f64 = asks.iter().map(|l| l.qty).sum();
        let imb = if bvol + avol > 0.0 { bvol / (bvol + avol) } else { 0.5 };
        let p = self.policy.as_ref().expect("RlMm without a loaded policy");
        let spread_ticks = (ba - bb) / self.params.quote_tick;
        let spread_z = (spread_ticks - p.spread_mu) / p.spread_sd;
        let ret = if self.rl_prev_mid.is_finite() && self.rl_prev_mid != 0.0 {
            (mid - self.rl_prev_mid) / self.rl_prev_mid
        } else {
            0.0
        };
        let f = [
            1.0,
            imb - 0.5,
            self.position / self.params.max_position,
            spread_z,
            ret * p.ret_scale,
        ];
        let (half_ticks, skew_mult) = p.act(&f);
        self.rl_prev_mid = mid;
        self.requote_params(now, half_ticks, skew_mult * RL_SKEW_TICKS_BASE);
    }

    /// Cancel-replace both quotes at decision time `now` with the fixed strategy constants.
    fn requote(&mut self, now: i64) {
        self.requote_params(now, self.half_spread, self.params.skew_ticks);
    }

    /// Cancel-replace both quotes with a caller-chosen half-spread and inventory-skew scale
    /// (both in ticks). The MM passes its constants; the RL policy passes its per-step choice.
    fn requote_params(&mut self, now: i64, half_spread_ticks: f64, skew_ticks: f64) {
        if self.bid.take().is_some() {
            self.stats.cancelled_unfilled += 1;
        }
        if self.ask.take().is_some() {
            self.stats.cancelled_unfilled += 1;
        }
        let max_pos = self.params.max_position;
        let active_ts = now + self.latency.entry_ns(now);

        // Target prices depend on the quote mode. AtTouch (equity, penny markets) joins the BBO;
        // MidOffset (crypto) quotes mid ± half-spread ∓ inventory skew, rounded to quote_tick.
        let (bid_px, ask_px) = match self.params.quote_mode {
            QuoteMode::AtTouch => {
                let bid_px = self.book.best_bid().map(|l| l.px);
                let ask_px = self.book.best_ask().map(|l| l.px);
                (bid_px, ask_px)
            }
            QuoteMode::MidOffset => {
                let Some(mid0) = self.book.mid() else { return };
                let tick = self.params.quote_tick;
                let eff_mid = if self.cfg.impact {
                    mid0 + self.kernel.impact(now) * tick
                } else {
                    mid0
                };
                let skew = (self.position / max_pos) * skew_ticks * tick;
                let half = half_spread_ticks * tick;
                let bid_px = ((eff_mid - half - skew) / tick).floor() * tick;
                let ask_px = ((eff_mid + half - skew) / tick).ceil() * tick;
                (Some(bid_px), Some(ask_px))
            }
        };

        if self.position < max_pos {
            if let Some(bid_px) = bid_px {
                if bid_px.is_finite() && bid_px > 0.0 {
                    self.bid = Some(self.make_order(Side::Bid, bid_px, active_ts));
                }
            }
        }
        if self.position > -max_pos {
            if let Some(ask_px) = ask_px {
                if ask_px.is_finite() && ask_px > 0.0 {
                    self.ask = Some(self.make_order(Side::Ask, ask_px, active_ts));
                }
            }
        }
    }

    fn make_order(&mut self, side: Side, px: f64, active_ts: i64) -> Order {
        let fill_time = if self.cfg.calibrated_fill {
            let depth = self.book.qty_at_tick(side, self.book.px_to_tick(px));
            let queue_frac = depth / (depth + self.params.lot_size); // ~1 behind real depth, 0 if empty
            let p1 = self
                .fill_model
                .p_fill(side, FillCriterion::Any, Horizon::S1, queue_frac);
            schedule_fill_time(active_ts, p1, &mut self.rng)
        } else {
            i64::MAX // naive: filled only by a real trade-through
        };
        Order { px, active_ts, fill_time }
    }
}

#[allow(clippy::too_many_arguments)]
fn run(path: &str, cfg: Config, seed: u64, grid_ns: i64, half_spread: f64, strategy: Strategy,
       rl_weights: &str, params: Params, fill_model: &CalibratedFillModel) -> Stats {
    let reader = NpzEventReader::open(path).expect("open npz");
    let policy = if strategy == Strategy::RlMm { Some(Policy::load(rl_weights)) } else { None };
    let latency: Box<dyn LatencyModel> = if cfg.calibrated_latency {
        Box::new(calibrated_race_latency(seed))
    } else {
        Box::new(ConstantLatency::new(params.naive_latency_ns, params.naive_latency_ns))
    };
    let mut sim = Sim {
        cfg,
        params,
        strategy,
        half_spread,
        book: L2Book::new(params.book_tick_size, params.lot_size),
        fill_model: fill_model.clone(),
        latency,
        kernel: PropagatorKernel::calibrated(),
        rng: Xor64::new(seed ^ 0x9E37_79B9_7F4A_7C15),
        cash: 0.0,
        position: 0.0,
        bid: None,
        ask: None,
        stats: Stats::default(),
        policy,
        rl_prev_mid: f64::NAN,
    };

    let mut next_grid = i64::MIN;
    let mut last_mid = f64::NAN;

    for ev in reader {
        let ev = ev.expect("read event");
        if ev.ev & LOCAL_EVENT == 0 {
            continue;
        }
        let now = ev.local_ts;
        let kind = ev.kind();

        // Calibrated fills are scheduled in continuous time — settle any that are due.
        if cfg.calibrated_fill {
            sim.settle_scheduled(now);
        }

        // Decision grid: cancel-replace quotes when we cross a boundary.
        if next_grid == i64::MIN {
            next_grid = now.div_euclid(grid_ns) * grid_ns + grid_ns;
        }
        while now > next_grid {
            match sim.strategy {
                Strategy::Mm => sim.requote(next_grid),
                Strategy::OfiTaker => sim.ofi_decide(next_grid),
                Strategy::RlMm => sim.rl_decide(next_grid),
            }
            next_grid += grid_ns;
        }

        match kind {
            DEPTH_EVENT | DEPTH_SNAPSHOT_EVENT | DEPTH_BBO_EVENT => {
                let side = if ev.ev & BUY_EVENT != 0 { Side::Bid } else { Side::Ask };
                sim.book.set_level(side, ev.px, ev.qty, now);
            }
            DEPTH_CLEAR_EVENT => {
                let has_buy = ev.ev & BUY_EVENT != 0;
                let has_sell = ev.ev & SELL_EVENT != 0;
                match (has_buy, has_sell) {
                    (true, false) => sim.book.clear_side(Side::Bid, Some(ev.px)),
                    (false, true) => sim.book.clear_side(Side::Ask, Some(ev.px)),
                    _ => sim.book.clear_all(),
                }
            }
            TRADE_EVENT => {
                let is_buy = ev.ev & BUY_EVENT != 0;
                if !cfg.calibrated_fill {
                    sim.settle_naive_trade(now, is_buy, ev.px);
                }
                if cfg.calibrated_latency {
                    sim.latency.on_trigger(now); // a trade is a race trigger (P2.3)
                }
            }
            _ => {}
        }
        if let Some(m) = sim.book.mid() {
            last_mid = m;
        }
    }

    sim.stats.final_position = sim.position;
    sim.stats.final_equity = sim.cash + sim.position * last_mid;
    sim.stats
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: backtest <file.npz> [--seed N] [--grid-ms N]");
        std::process::exit(2);
    }
    let path = &args[1];
    let mut seed = 42u64;
    let mut grid_ms = 1000i64;
    let mut half_spread = HALF_SPREAD_TICKS; // strategy knob (P4)
    let mut csv = false; // machine-readable output for the ablation harness
    let mut strategy = Strategy::Mm;
    let mut strat_name = "mm";
    let mut rl_weights = "experiments/rl/rl_mm.weights.txt".to_string();
    let mut instrument = "crypto";
    let mut params = CRYPTO;
    let mut fill_table_path: Option<String> = None;
    // Per-flag overrides are applied AFTER the preset, so `--instrument equity --lot 200` works.
    let (mut ov_lot, mut ov_maxpos, mut ov_makerfee, mut ov_takerfee,
         mut ov_tick, mut ov_scale, mut ov_quote): (Option<f64>, Option<f64>, Option<f64>,
         Option<f64>, Option<f64>, Option<f64>, Option<QuoteMode>) =
        (None, None, None, None, None, None, None);
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => { seed = args[i + 1].parse().expect("bad seed"); i += 2; }
            "--grid-ms" => { grid_ms = args[i + 1].parse().expect("bad grid-ms"); i += 2; }
            "--half-spread" => { half_spread = args[i + 1].parse().expect("bad half-spread"); i += 2; }
            "--rl-weights" => { rl_weights = args[i + 1].clone(); i += 2; }
            "--instrument" => {
                instrument = match args[i + 1].as_str() {
                    "crypto" => "crypto",
                    "equity" => "equity",
                    s => { eprintln!("unknown instrument: {s} (use crypto|equity)"); std::process::exit(2); }
                };
                params = if instrument == "equity" { EQUITY } else { CRYPTO };
                i += 2;
            }
            "--fill-table" => { fill_table_path = Some(args[i + 1].clone()); i += 2; }
            "--lot" => { ov_lot = Some(args[i + 1].parse().expect("bad lot")); i += 2; }
            "--max-pos" => { ov_maxpos = Some(args[i + 1].parse().expect("bad max-pos")); i += 2; }
            "--maker-fee" => { ov_makerfee = Some(args[i + 1].parse().expect("bad maker-fee")); i += 2; }
            "--taker-fee" => { ov_takerfee = Some(args[i + 1].parse().expect("bad taker-fee")); i += 2; }
            "--tick" => { ov_tick = Some(args[i + 1].parse().expect("bad tick")); i += 2; }
            "--price-scale" => { ov_scale = Some(args[i + 1].parse().expect("bad price-scale")); i += 2; }
            "--quote-mode" => {
                ov_quote = Some(match args[i + 1].as_str() {
                    "offset" => QuoteMode::MidOffset,
                    "touch" => QuoteMode::AtTouch,
                    s => { eprintln!("unknown quote-mode: {s} (use offset|touch)"); std::process::exit(2); }
                });
                i += 2;
            }
            "--strategy" => {
                strat_name = match args[i + 1].as_str() {
                    "mm" => "mm",
                    "ofi" => "ofi",
                    "rl" => "rl",
                    s => { eprintln!("unknown strategy: {s} (use mm|ofi|rl)"); std::process::exit(2); }
                };
                strategy = match strat_name {
                    "ofi" => Strategy::OfiTaker,
                    "rl" => Strategy::RlMm,
                    _ => Strategy::Mm,
                };
                i += 2;
            }
            "--csv" => { csv = true; i += 1; }
            a => { eprintln!("unknown arg: {a}"); std::process::exit(2); }
        }
    }

    // Apply overrides on top of the preset. Fee overrides keep the preset's fee *kind* (Rate for
    // crypto, PerShare for equity); only the magnitude is overridden.
    if let Some(v) = ov_lot { params.lot_size = v; }
    if let Some(v) = ov_maxpos { params.max_position = v; }
    if let Some(v) = ov_tick { params.quote_tick = v; }
    if let Some(v) = ov_scale { params.price_scale = v; }
    if let Some(m) = ov_quote { params.quote_mode = m; }
    if let Some(v) = ov_makerfee {
        params.maker_fee = match params.maker_fee { Fee::Rate(_) => Fee::Rate(v), Fee::PerShare(_) => Fee::PerShare(v) };
    }
    if let Some(v) = ov_takerfee {
        params.taker_fee = match params.taker_fee { Fee::Rate(_) => Fee::Rate(v), Fee::PerShare(_) => Fee::PerShare(v) };
    }

    // The RL policy's weights and features are calibrated to crypto BTCUSDT; refuse equity.
    if strategy == Strategy::RlMm && instrument == "equity" {
        eprintln!("--strategy rl is crypto-only (weights trained on BTCUSDT); not supported with --instrument equity");
        std::process::exit(2);
    }

    // Fill model: default compiled crypto curves, or runtime-loaded (per-asset) via --fill-table.
    let fill_model = match &fill_table_path {
        Some(p) => CalibratedFillModel::from_file(p),
        None => CalibratedFillModel::new(),
    };

    let grid_ns = grid_ms * 1_000_000;
    let scale = params.price_scale;

    let configs = [
        Config { name: "naive", calibrated_fill: false, calibrated_latency: false, impact: false },
        Config { name: "+fill", calibrated_fill: true, calibrated_latency: false, impact: false },
        Config { name: "+fill+latency", calibrated_fill: true, calibrated_latency: true, impact: false },
        Config { name: "+fill+latency+impact", calibrated_fill: true, calibrated_latency: true, impact: true },
    ];

    if csv {
        // one row per config; header lets the P4 harness (experiments/ablation) parse it directly.
        println!("strategy,config,half_spread,seed,fills,buys,sells,pnl,fees,end_pos,cancel");
        for cfg in configs {
            let s = run(path, cfg, seed, grid_ns, half_spread, strategy, &rl_weights, params, &fill_model);
            println!(
                "{},{},{},{},{},{},{},{:.6},{:.6},{:.6},{}",
                strat_name, cfg.name, half_spread, seed, s.fills, s.buy_fills, s.sell_fills,
                s.final_equity / scale, s.fees / scale, s.final_position, s.cancelled_unfilled
            );
        }
        return;
    }

    println!("HFT-SimLab P2.5/P2.6 ablation backtest — {path}  (instrument={instrument}, grid={grid_ms}ms, seed={seed}, strategy={strat_name}, half_spread={half_spread})");
    println!("PnL is mark-to-market in {} (cash + position*last_mid, /{:.0} price-scale). 'fees' is NET of rebates (can be negative for equity).", params.currency, scale);
    let pnl_hdr = format!("pnl({})", params.currency);
    println!(
        "{:>22} | {:>7} | {:>7} | {:>7} | {:>12} | {:>8} | {:>8} | {:>9}",
        "config", "fills", "buys", "sells", pnl_hdr, "fees", "end_pos", "cancel"
    );
    println!("{}", "-".repeat(96));
    for cfg in configs {
        let s = run(path, cfg, seed, grid_ns, half_spread, strategy, &rl_weights, params, &fill_model);
        println!(
            "{:>22} | {:>7} | {:>7} | {:>7} | {:>12.4} | {:>8.4} | {:>8.4} | {:>9}",
            cfg.name, s.fills, s.buy_fills, s.sell_fills, s.final_equity / scale, s.fees / scale,
            s.final_position, s.cancelled_unfilled
        );
    }
}
