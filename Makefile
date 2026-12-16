# HFT-SimLab — reproducible entry points.
PY := .venv/bin/python
NPZ ?= data/btcusdt_20260501_0000_0656.npz

.PHONY: ablation backtest-bin paper journal

# P4: the sim-to-real ablation harness (strategy x realism-config x seed -> PnL waterfall).
ablation: backtest-bin
	$(PY) experiments/ablation/run_ablation.py --npz $(NPZ)

backtest-bin:
	cd core && cargo build --release --bin backtest

# P5: build the preprint PDF from the clean paper (pandoc + tectonic; figures from experiments/).
# STIX Two (Text+Math) covers the Unicode math/greek glyphs; Menlo covers symbols inside code spans.
paper:
	pandoc paper/paper_clean.md -o paper/paper.pdf \
	  --pdf-engine=tectonic --resource-path=paper:. \
	  -V geometry:margin=1in -V fontsize=10pt -V linkcolor=blue \
	  -V mainfont="STIX Two Text" -V mathfont="STIX Two Math" -V monofont="Menlo" \
	  -H paper/preamble.tex

# P5: build the plain-English journal walkthrough PDF (same font/glyph setup as the paper).
journal:
	pandoc docs/JOURNAL_WALKTHROUGH.md -o docs/JOURNAL_WALKTHROUGH.pdf \
	  --pdf-engine=tectonic \
	  -V mainfont="STIX Two Text" -V mathfont="STIX Two Math" -V monofont="Menlo" \
	  -H paper/preamble.tex
