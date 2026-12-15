//! P6.2 pt 2 / P6 Step 5 — driver for the true order-ID FIFO fill reconstruction
//! (`lob_core::true_fill`).
//!
//! Streams a converted LOBSTER `.npz` through the FIFO engine. Two output modes:
//!
//! EVAL (default) — emit a per-fill CSV (the true-FIFO `real` arm, the trade-through `naive` arm,
//!   and, when `--fill-table` is given, the calibrated `+fill` arm; one `rule` column) plus a
//!   `SUMMARY {...}` JSON line on stderr. Step 5's L3 anchor reads this.
//!
//! LABEL (`--emit-labels`) — emit a per-grid-step CSV of the at-touch quote's FIFO fill OUTCOME
//!   (`queue_frac`, `filled`, `in_window`), the ground truth that the AAPL fill model is calibrated
//!   on (morning slice, in-window only). The PnL arms are suppressed.
//!
//! Usage:
//!   true_fill <file.npz> [--grid-ms N]                 clean zero-latency comparison (default)
//!   true_fill <file.npz> --fill-table T [--seed S]     also run the calibrated +fill arm
//!   true_fill <file.npz> --quote-window A-B            quote only in [A,B) ms-since-midnight
//!   true_fill <file.npz> --emit-labels                 emit FIFO fill labels instead of PnL
//!   true_fill <file.npz> --match-backtest              reproduce backtest's equity naive row exactly
//!   true_fill <file.npz> --trace-quote                 hand-trace the first in-window real fill

use std::env;

use lob_core::book::Side;
use lob_core::fill::CalibratedFillModel;
use lob_core::true_fill::{Config, Driver, Rule};
use lob_core::NpzEventReader;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: true_fill <file.npz> [--grid-ms N] [--fill-table T] [--seed S] \
                   [--quote-window A-B] [--emit-labels] [--match-backtest] [--trace-quote]");
        std::process::exit(2);
    }
    let path = &args[1];
    let mut grid_ms = 1000i64;
    let mut match_backtest = false;
    let mut trace = false;
    let mut emit_labels = false;
    let mut fill_table: Option<String> = None;
    let mut seed: u64 = 1;
    let mut window: Option<(i64, i64)> = None; // ms since midnight
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--grid-ms" => {
                grid_ms = args[i + 1].parse().expect("bad grid-ms");
                i += 2;
            }
            "--match-backtest" => {
                match_backtest = true;
                i += 1;
            }
            "--trace-quote" => {
                trace = true;
                i += 1;
            }
            "--emit-labels" => {
                emit_labels = true;
                i += 1;
            }
            "--fill-table" => {
                fill_table = Some(args[i + 1].clone());
                i += 2;
            }
            "--seed" => {
                seed = args[i + 1].parse().expect("bad seed");
                i += 2;
            }
            "--quote-window" => {
                let (a, b) = args[i + 1]
                    .split_once('-')
                    .expect("--quote-window wants A-B in ms-since-midnight");
                window = Some((
                    a.parse::<i64>().expect("bad window start") * 1_000_000,
                    b.parse::<i64>().expect("bad window end") * 1_000_000,
                ));
                i += 2;
            }
            a => {
                eprintln!("unknown arg: {a}");
                std::process::exit(2);
            }
        }
    }

    let grid_ns = grid_ms * 1_000_000;
    let mut cfg = if match_backtest {
        Config::equity_match_backtest(grid_ns)
    } else {
        Config::equity(grid_ns)
    };
    if let Some((a, b)) = window {
        cfg.window_start = a;
        cfg.window_end = b;
    }

    let reader = NpzEventReader::open(path).expect("open npz");
    let mut d = Driver::new(cfg);
    if trace {
        d.set_trace(true);
    }
    if emit_labels {
        d.set_emit_labels(true);
    }
    if let Some(tbl) = &fill_table {
        d.set_fill_model(CalibratedFillModel::from_file(tbl), seed);
    }
    for ev in reader {
        let ev = ev.expect("read event");
        d.process(&ev);
    }

    if emit_labels {
        let s = d.finish();
        // LABEL mode: one row per grid-step at-touch placement, FIFO fill outcome.
        println!("ts_placed,side,queue_frac,shares_ahead,level_qty,filled,in_window");
        for l in d.labels() {
            let side = if l.side == Side::Bid { 0 } else { 1 };
            println!(
                "{},{},{:.6},{:.0},{:.0},{},{}",
                l.ts_placed,
                side,
                l.queue_frac,
                l.shares_ahead,
                l.level_qty,
                l.filled as u8,
                l.in_window as u8,
            );
        }
        eprintln!(
            "LABELS {} rows (fifo_violations={})",
            d.labels().len(),
            s.fifo_violations
        );
        return;
    }

    let s = d.finish();

    // Per-fill CSV to stdout (one schema; naive/fill rows leave real-only columns blank).
    println!("rule,fill_ts,side,tick,price,shares,mid_at_fill,markout_1s,markout_10s,shares_ahead_at_place,in_window");
    let cell = |o: Option<f64>| match o {
        Some(v) => format!("{v:.4}"),
        None => String::new(),
    };
    for f in d.fills() {
        let side = if f.side == Side::Bid { "bid" } else { "ask" };
        let (sap, iw) = match f.rule {
            Rule::Real => (
                format!("{:.0}", f.shares_ahead_at_place),
                match f.in_window {
                    Some(true) => "1",
                    Some(false) => "0",
                    None => "",
                }
                .to_string(),
            ),
            Rule::Naive | Rule::Fill => (String::new(), String::new()),
        };
        println!(
            "{},{},{},{},{:.0},{:.0},{:.4},{},{},{},{}",
            f.rule.as_str(),
            f.ts,
            side,
            f.tick,
            f.px,
            f.shares,
            f.mid_at_fill,
            cell(f.markout_1s),
            cell(f.markout_10s),
            sap,
            iw,
        );
    }

    // Summary to stderr (one JSON line; the figure script reads it, humans eyeball it).
    eprintln!(
        "SUMMARY {{\"mode\":\"{}\",\"grid_ms\":{},\"seed\":{},\"pnl_real_all\":{:.6},\
\"pnl_real_inwindow\":{:.6},\"pnl_naive\":{:.6},\"pnl_fill\":{:.6},\"g_naive_all\":{:.6},\
\"g_naive_inwindow\":{:.6},\"g_fill_inwindow\":{:.6},\"n_fills_real\":{},\"n_fills_naive\":{},\
\"n_fills_fill\":{},\"filled_shares_real\":{:.0},\"in_window_frac\":{:.6},\
\"mean_markout_1s\":{:.6},\"mean_markout_10s\":{:.6},\"fifo_violations\":{}}}",
        if match_backtest { "match_backtest" } else { "clean" },
        grid_ms,
        seed,
        s.pnl_real_all,
        s.pnl_real_inwindow,
        s.pnl_naive,
        s.pnl_fill,
        (s.pnl_naive - s.pnl_real_all).abs(),
        (s.pnl_naive - s.pnl_real_inwindow).abs(),
        (s.pnl_fill - s.pnl_real_inwindow).abs(),
        s.n_fills_real,
        s.n_fills_naive,
        s.n_fills_fill,
        s.filled_shares_real,
        s.in_window_frac,
        s.mean_markout_1s,
        s.mean_markout_10s,
        s.fifo_violations,
    );
}
