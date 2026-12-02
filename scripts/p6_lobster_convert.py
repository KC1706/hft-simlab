"""P6.1: Convert a LOBSTER message file -> hftbacktest .npz event format.

LOBSTER (lobsterdata.com, NASDAQ TotalView-ITCH reconstruction) ships two row-aligned CSVs per
ticker-day: a *message* file (one order event per row) and an *orderbook* file (the top-N book
after each event). Unlike our crypto L2 feed, the message file is genuine **L3** — every row
carries a unique Order ID (col 3), which is what lets us reconstruct true queue positions in P6.2.

This converter turns the message file into the same 64-byte Event stream our Rust core already
replays (events.rs / npz.rs), so the whole downstream pipeline (book, ablation) is reused unchanged.

Message columns (see data/lobster_sample/LOBSTER_SampleFiles_ReadMe.txt):
    1 Time (sec after midnight, decimal)  2 Type  3 Order ID  4 Size  5 Price(x10000)  6 Direction
Types: 1 submit, 2 partial-cancel, 3 delete, 4 visible-exec, 5 hidden-exec, 7 halt.
Direction: +1 buy limit (bid side), -1 sell limit (ask side).

Reconstruction (aggregate L2 view, which our L2Book holds):
    type 1              -> agg[side, price] += size      (new resting liquidity)
    type 2 / 3 / 4      -> agg[side, price] -= size      (cancel / delete / resting order executed)
    type 5              -> no change to the VISIBLE book  (hidden order, not displayed)

**Seeding:** the message file starts at 09:30 but the book already holds pre-open resting orders
that have NO submission message (LOBSTER begins recording at market open). Replaying from an empty
book therefore underflows the moment those orders are cancelled/executed. LOBSTER's own convention
is that orderbook row i = the book AFTER message i, so we seed our book from orderbook row 0 (state
after message 0), emit it as DEPTH_SNAPSHOT_EVENTs (kept in the .npz so it is self-contained), then
replay messages 1..n-1 as DEPTH_EVENT deltas. Row 0 is the seed, not a comparison. The seed only
captures the top 10 levels the sample provides, so a cancel of a pre-open order *deeper than level
10* still underflows (clamped, harmless — it never enters the top-10 we validate); if a pre-open
level-11+ order is ever promoted into the top-10 it cannot be reconstructed from level-10 data —
that residual is the known truncation limit of level-10 LOBSTER, reported by the parity check.

Each delta event sets the level to its NEW aggregate quantity (qty 0 deletes the level, matching
L2Book::set_level). The P6.1 parity check (bin/lobster_parity.rs) applies the snapshot, then aligns
each delta event to orderbook rows 1..n-1.

Price is kept as the raw integer (dollars x 10000) with tick_size=1.0 in the book, so every distinct
price is its own tick and the reconstruction is exact to the integer — no float rounding anywhere.

Usage:
    .venv/bin/python scripts/p6_lobster_convert.py \
        --message   data/lobster_sample/AAPL_2012-06-21_34200000_57600000_message_10.csv \
        --orderbook data/lobster_sample/AAPL_2012-06-21_34200000_57600000_orderbook_10.csv \
        --out       data/aapl_2012-06-21.npz
"""
import argparse

import numpy as np

# Event-kind + attribute-bit constants (must match core/src/events.rs).
DEPTH_EVENT = 1
TRADE_EVENT = 2
DEPTH_SNAPSHOT_EVENT = 4
BUY_EVENT = 1 << 29   # bid side / buyer-initiated trade
SELL_EVENT = 1 << 28  # ask side / seller-initiated trade
EXCH_EVENT = 1 << 31
LOCAL_EVENT = 1 << 30

ASK_SENTINEL = 9_999_999_999    # LOBSTER padding for an unoccupied ask level
BID_SENTINEL = -9_999_999_999   # ... and bid level

# hftbacktest's exact 64-byte structured dtype (must match npz.rs EXPECTED_DESCR).
EVENT_DTYPE = np.dtype([
    ("ev", "<u8"), ("exch_ts", "<i8"), ("local_ts", "<i8"),
    ("px", "<f8"), ("qty", "<f8"), ("order_id", "<u8"),
    ("ival", "<i8"), ("fval", "<f8"),
])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--message", required=True, help="LOBSTER *_message_*.csv")
    ap.add_argument("--orderbook", required=True, help="LOBSTER *_orderbook_*.csv (for the seed row)")
    ap.add_argument("--out", required=True, help="output .npz (single 'data' member)")
    ap.add_argument("--emit-trades", action="store_true",
                    help="also emit a TRADE_EVENT before each visible-execution (type-4) DEPTH_EVENT "
                         "(aggressor side = opposite of LOBSTER direction). Needed for naive fills "
                         "and impact on the equity backtest (P6.2); hidden execs (type 5) excluded.")
    args = ap.parse_args()

    # LOBSTER message files are small (a full AAPL day ~0.4M rows); read all 6 columns at once.
    raw = np.loadtxt(args.message, delimiter=",", dtype=np.float64)
    n = raw.shape[0]
    print(f"read {n} message rows from {args.message}")

    t = raw[:, 0]                      # seconds after midnight (decimal)
    typ = raw[:, 1].astype(np.int64)
    oid = raw[:, 2].astype(np.int64)
    size = raw[:, 3].astype(np.int64)
    price = raw[:, 4].astype(np.int64)  # dollars x 10000 (its own tick)
    direction = raw[:, 5].astype(np.int64)

    ts_ns = np.rint(t * 1e9).astype(np.int64)  # seconds -> nanoseconds (our Event unit)

    # Seed from orderbook row 0 (state AFTER message 0). Only the first line is needed.
    with open(args.orderbook) as f:
        seed_cols = [int(x) for x in f.readline().strip().split(",")]
    nlev = len(seed_cols) // 4

    # Running aggregate book: (direction, price) -> total resting shares. +1 bid, -1 ask.
    agg: dict[tuple[int, int], int] = {}
    seed_events: list[tuple[int, int, int]] = []  # (direction, price, qty) for snapshot emission
    for l in range(nlev):
        ap_, as_, bp_, bs_ = seed_cols[4 * l: 4 * l + 4]
        if ap_ != ASK_SENTINEL and as_ > 0:
            agg[(-1, ap_)] = as_
            seed_events.append((-1, ap_, as_))
        if bp_ != BID_SENTINEL and bs_ > 0:
            agg[(1, bp_)] = bs_
            seed_events.append((1, bp_, bs_))

    # Output = snapshot seed events + one delta event per message row 1..n-1
    # (+ one TRADE_EVENT per visible execution, sequenced before its depth delta, if --emit-trades).
    n_trades = int((typ[1:] == 4).sum()) if args.emit_trades else 0
    out = np.zeros(len(seed_events) + (n - 1) + n_trades, dtype=EVENT_DTYPE)
    seed_ts = ts_ns[0]
    for j, (d, px, qty) in enumerate(seed_events):
        side_bit = BUY_EVENT if d == 1 else SELL_EVENT
        out[j]["ev"] = DEPTH_SNAPSHOT_EVENT | side_bit | EXCH_EVENT | LOCAL_EVENT
        out[j]["exch_ts"] = seed_ts
        out[j]["local_ts"] = seed_ts
        out[j]["px"] = float(px)
        out[j]["qty"] = float(qty)
        out[j]["ival"] = 0            # seed marker

    n_clamped = 0
    n_trades_emitted = 0
    w = len(seed_events)
    for i in range(1, n):             # message 0 is already captured by the seed
        d = direction[i]
        side_bit = BUY_EVENT if d == 1 else SELL_EVENT
        key = (d, price[i])
        et = typ[i]

        if et == 1:            # submission: add resting liquidity
            agg[key] = agg.get(key, 0) + size[i]
        elif et in (2, 3, 4):  # cancel / delete / resting order executed: remove liquidity
            new_q = agg.get(key, 0) - size[i]
            if new_q < 0:
                new_q = 0       # pre-open order deeper than the level-10 seed; harmless off-book
                n_clamped += 1
            if new_q == 0:
                agg.pop(key, None)
            else:
                agg[key] = new_q
        # et == 5 (hidden execution): visible book unchanged -> emit a no-op at current qty.

        # A visible execution (type 4) is a trade print. Emit it BEFORE the depth delta it induces,
        # at the same timestamp, so downstream logic (naive fills, queue advancement) sees the trade
        # before the level shrinks — the trade-before-depth invariant scripts/p0_convert.py enforces.
        # The executed order is a RESTING limit order whose own side is `direction`; the AGGRESSOR is
        # the incoming order on the OPPOSITE side. direction -1 = a resting sell-limit (ask) was hit
        # -> the aggressor BOUGHT -> BUY_EVENT. direction +1 = a resting bid was hit -> aggressor
        # SOLD -> SELL_EVENT. So the trade's side bit is the opposite of the resting-order side bit.
        if args.emit_trades and et == 4:
            aggressor_bit = BUY_EVENT if d == -1 else SELL_EVENT
            # Sign invariant: aggressor is always the opposite side of the executed resting order.
            assert aggressor_bit != side_bit, (
                f"row {i}: trade aggressor side must be opposite of resting-order side "
                f"(direction={d})")
            out[w]["ev"] = TRADE_EVENT | aggressor_bit | EXCH_EVENT | LOCAL_EVENT
            out[w]["exch_ts"] = ts_ns[i]
            out[w]["local_ts"] = ts_ns[i]
            out[w]["px"] = float(price[i])
            out[w]["qty"] = float(size[i])     # trade size = this execution's share count
            out[w]["order_id"] = oid[i]        # the resting order that was executed (L3 ground truth)
            out[w]["ival"] = et
            w += 1
            n_trades_emitted += 1

        out[w]["ev"] = DEPTH_EVENT | side_bit | EXCH_EVENT | LOCAL_EVENT
        out[w]["exch_ts"] = ts_ns[i]
        out[w]["local_ts"] = ts_ns[i]
        out[w]["px"] = float(price[i])
        out[w]["qty"] = float(agg.get(key, 0))   # NEW aggregate level quantity
        out[w]["order_id"] = oid[i]
        out[w]["ival"] = et           # LOBSTER event type, kept for P6.2 fill logic
        out[w]["fval"] = float(size[i])  # this message's OWN order size (per-order, for P6.2 FIFO)
        w += 1

    assert w == len(out), f"event count mismatch: wrote {w}, allocated {len(out)}"
    if n_clamped:
        print(f"note: {n_clamped} off-book deep cancels clamped to 0 (pre-open, beyond level-{nlev} seed)")
    if args.emit_trades:
        print(f"emitted {n_trades_emitted} TRADE_EVENTs (visible executions, type 4; hidden type-5 excluded)")

    # np.savez writes a single zip member 'data.npy' with our dtype -> npz.rs reads it directly.
    np.savez_compressed(args.out, data=out)
    # np.savez appends .npz; normalize the printed path.
    final = args.out if args.out.endswith(".npz") else args.out + ".npz"
    print(f"wrote {len(out)} events ({n} message rows) -> {final}")
    print(f"first ts(ns): {out[0]['exch_ts']}  last ts(ns): {out[-1]['exch_ts']}")


if __name__ == "__main__":
    main()
