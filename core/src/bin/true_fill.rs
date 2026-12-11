//! P6.2 pt 2 — driver for the true order-ID FIFO fill reconstruction (`lob_core::true_fill`).
//!
//! Streams a converted LOBSTER `.npz` through the FIFO engine and emits a per-fill CSV (both the
//! true-FIFO `real` arm and the trade-through `naive` arm, one `rule` column), for Step 5's
//! block-bootstrap + L3-anchor figure. Summary scalars go to stderr as one `SUMMARY {...}` line so
//! `pl.read_csv(stdout)` sees a single clean schema.
//!
//! Usage:
//!   true_fill <file.npz> [--grid-ms N]        clean zero-latency comparison (default)
//!   true_fill <file.npz> --match-backtest     reproduce backtest's equity naive row exactly (cross-check)
//!   true_fill <file.npz> --trace-quote         also hand-trace the first in-window real fill (stderr)

use std::env;

use lob_core::book::Side;
use lob_core::true_fill::{Config, Driver, Rule};
use lob_core::NpzEventReader;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: true_fill <file.npz> [--grid-ms N] [--match-backtest] [--trace-quote]");
        std::process::exit(2);
    }
    let path = &args[1];
    let mut grid_ms = 1000i64;
    let mut match_backtest = false;
    let mut trace = false;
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
            a => {
                eprintln!("unknown arg: {a}");
                std::process::exit(2);
            }
        }
    }

    let grid_ns = grid_ms * 1_000_000;
    let cfg = if match_backtest {
        Config::equity_match_backtest(grid_ns)
    } else {
        Config::equity(grid_ns)
    };

    let reader = NpzEventReader::open(path).expect("open npz");
    let mut d = Driver::new(cfg);
    if trace {
        d.set_trace(true);
    }
    for ev in reader {
        let ev = ev.expect("read event");
        d.process(&ev);
    }
    let s = d.finish();

    // Per-fill CSV to stdout (one schema; naive rows leave real-only columns blank).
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
            Rule::Naive => (String::new(), String::new()),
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
        "SUMMARY {{\"mode\":\"{}\",\"grid_ms\":{},\"pnl_real_all\":{:.6},\"pnl_real_inwindow\":{:.6},\
\"pnl_naive\":{:.6},\"g_naive_all\":{:.6},\"g_naive_inwindow\":{:.6},\"n_fills_real\":{},\
\"n_fills_naive\":{},\"filled_shares_real\":{:.0},\"in_window_frac\":{:.6},\
\"mean_markout_1s\":{:.6},\"mean_markout_10s\":{:.6},\"fifo_violations\":{}}}",
        if match_backtest { "match_backtest" } else { "clean" },
        grid_ms,
        s.pnl_real_all,
        s.pnl_real_inwindow,
        s.pnl_naive,
        (s.pnl_naive - s.pnl_real_all).abs(),
        (s.pnl_naive - s.pnl_real_inwindow).abs(),
        s.n_fills_real,
        s.n_fills_naive,
        s.filled_shares_real,
        s.in_window_frac,
        s.mean_markout_1s,
        s.mean_markout_10s,
        s.fifo_violations,
    );
}
