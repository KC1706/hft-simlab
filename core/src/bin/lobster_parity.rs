//! P6.1 — Bit-exact parity check: our L2Book reconstruction vs LOBSTER's own orderbook file.
//!
//! LOBSTER ships a *message* file (order events) and an *orderbook* file (the top-N book after
//! each event), row-for-row aligned. scripts/p6_lobster_convert.py turns the message file into our
//! 64-byte Event .npz, emitting one DEPTH_EVENT per message row. This binary replays that .npz
//! through our own `L2Book` and asserts the resulting top-10 matches LOBSTER's orderbook row
//! EXACTLY, for every one of the ~400k rows. Zero mismatches = our order-event -> book
//! reconstruction is identical to LOBSTER's independent ITCH reconstruction, which validates the
//! whole L3 ingestion path (converter + set_level) on real ground-truth data, for $0, before we
//! buy any additional days (Phase 6 principle).
//!
//! Because prices are carried as the raw integer (dollars x 10000) with tick_size=1.0, the
//! comparison is exact integer equality — no float tolerance.
//!
//! Orderbook CSV layout (readme): 4 columns per level, level-major:
//!   AskPrice_l, AskSize_l, BidPrice_l, BidSize_l, ...
//! Unoccupied levels are padded: ask price 9999999999 / bid price -9999999999, size 0.
//!
//! Usage: lobster_parity <events.npz> <orderbook.csv> [--levels N] [--max-rows N]

use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};

use lob_core::book::{L2Book, Side};
use lob_core::events::{BUY_EVENT, DEPTH_EVENT, DEPTH_SNAPSHOT_EVENT};
use lob_core::NpzEventReader;

const ASK_SENTINEL: i64 = 9_999_999_999;
const BID_SENTINEL: i64 = -9_999_999_999;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: lobster_parity <events.npz> <orderbook.csv> [--levels N] [--max-rows N]");
        std::process::exit(2);
    }
    let npz_path = &args[1];
    let book_path = &args[2];
    let mut levels = 10usize;
    let mut max_rows = u64::MAX;
    let mut i = 3;
    while i < args.len() {
        match args[i].as_str() {
            "--levels" => { levels = args[i + 1].parse().expect("bad levels"); i += 2; }
            "--max-rows" => { max_rows = args[i + 1].parse().expect("bad max-rows"); i += 2; }
            a => { eprintln!("unknown arg: {a}"); std::process::exit(2); }
        }
    }

    let reader = NpzEventReader::open(npz_path).expect("open npz");
    let book_file = BufReader::new(File::open(book_path).expect("open orderbook csv"));
    let mut book_lines = book_file.lines();

    // tick_size=1.0: each distinct integer price is its own tick -> exact reconstruction.
    let mut book = L2Book::new(1.0, 1.0);

    // Orderbook row 0 is the seed (state after message 0); the converter captured it as
    // snapshot events, so skip it here. Delta events then align to rows 1..n-1.
    book_lines.next().expect("orderbook has no rows").expect("read seed line");

    let mut row: u64 = 1; // orderbook row index the next delta compares against
    let mut mismatches: u64 = 0;
    let mut shown = 0;

    for ev in reader {
        let ev = ev.expect("read event");
        let side = if ev.ev & BUY_EVENT != 0 { Side::Bid } else { Side::Ask };

        // Seed snapshot events: build the initial book, no comparison, no row consumed.
        if ev.kind() == DEPTH_SNAPSHOT_EVENT {
            book.set_level(side, ev.px, ev.qty, ev.exch_ts);
            continue;
        }

        // Non-depth events (e.g. TRADE_EVENTs emitted by `--emit-trades`) do not change the visible
        // book and do NOT correspond to an orderbook row — skip them before consuming a row, so the
        // depth deltas stay aligned to orderbook rows 1..n-1 whether or not trades are interleaved.
        if ev.kind() != DEPTH_EVENT {
            continue;
        }

        if row - 1 >= max_rows {
            break;
        }

        // Delta event: apply exactly as replay.rs does, then compare to the next orderbook row.
        book.set_level(side, ev.px, ev.qty, ev.exch_ts);

        let line = match book_lines.next() {
            Some(l) => l.expect("read orderbook line"),
            None => {
                eprintln!("orderbook file ended at row {row}; npz has more delta events");
                mismatches += 1;
                break;
            }
        };
        let cols: Vec<i64> = line
            .trim()
            .split(',')
            .map(|s| s.trim().parse::<i64>().expect("parse orderbook int"))
            .collect();

        let asks = book.top_n(Side::Ask, levels);
        let bids = book.top_n(Side::Bid, levels);

        let mut row_bad = false;
        for l in 0..levels {
            let base = l * 4;
            let (exp_ap, exp_as, exp_bp, exp_bs) =
                (cols[base], cols[base + 1], cols[base + 2], cols[base + 3]);

            let (act_ap, act_as) = match asks.get(l) {
                Some(lv) => (lv.px.round() as i64, lv.qty.round() as i64),
                None => (ASK_SENTINEL, 0),
            };
            let (act_bp, act_bs) = match bids.get(l) {
                Some(lv) => (lv.px.round() as i64, lv.qty.round() as i64),
                None => (BID_SENTINEL, 0),
            };

            if act_ap != exp_ap || act_as != exp_as || act_bp != exp_bp || act_bs != exp_bs {
                row_bad = true;
                if shown < 10 {
                    eprintln!(
                        "MISMATCH row {row} level {}: ask got ({act_ap},{act_as}) exp ({exp_ap},{exp_as}) | bid got ({act_bp},{act_bs}) exp ({exp_bp},{exp_bs})",
                        l + 1
                    );
                    shown += 1;
                }
            }
        }
        if row_bad {
            mismatches += 1;
        }
        row += 1;
    }

    println!("lobster_parity: compared {} rows, {mismatches} with a mismatch ({levels} levels)", row - 1);
    if mismatches == 0 {
        println!("PARITY OK — our L2Book reproduces LOBSTER's orderbook exactly.");
    } else {
        std::process::exit(1);
    }
}
