| day | subject | component | ΔPnL (USDT) | 95% BCa CI | BH p | sig |
|---|---|---|---:|---|---:|:-:|
| A (2026-05-01, calibration) | mm(1/2=20) | fill | +1.81 | [+1.45, +2.13] | 0.000 | yes |
| A (2026-05-01, calibration) | mm(1/2=20) | latency | -0.16 | [-0.62, +0.30] | 0.607 | no |
| A (2026-05-01, calibration) | mm(1/2=20) | impact | -3.91 | [-4.44, -3.33] | 0.000 | yes |
| A (2026-05-01, calibration) | mm(1/2=40) | fill | +2.80 | [+2.27, +3.27] | 0.000 | yes |
| A (2026-05-01, calibration) | mm(1/2=40) | latency | -0.54 | [-1.07, +0.03] | 0.086 | no |
| A (2026-05-01, calibration) | mm(1/2=40) | impact | -1.91 | [-2.41, -1.34] | 0.000 | yes |
| A (2026-05-01, calibration) | mm(1/2=60) | fill | -2.38 | [-2.86, -1.87] | 0.000 | yes |
| A (2026-05-01, calibration) | mm(1/2=60) | latency | -0.24 | [-0.84, +0.35] | 0.533 | no |
| A (2026-05-01, calibration) | mm(1/2=60) | impact | -1.17 | [-1.79, -0.59] | 0.001 | yes |
| A (2026-05-01, calibration) | mm(1/2=80) | fill | -7.16 | [-7.64, -6.70] | 0.000 | yes |
| A (2026-05-01, calibration) | mm(1/2=80) | latency | +0.62 | [-0.01, +1.23] | 0.077 | no |
| A (2026-05-01, calibration) | mm(1/2=80) | impact | -1.27 | [-1.94, -0.59] | 0.000 | yes |
| A (2026-05-01, calibration) | ofi-taker | fill | +0.00 | (deterministic) | 1.000 | no |
| A (2026-05-01, calibration) | ofi-taker | latency | +0.00 | (deterministic) | 1.000 | no |
| A (2026-05-01, calibration) | ofi-taker | impact | -3.80 | [-3.80, -3.80] | 0.000 | yes |
| A (2026-05-01, calibration) | rl-mm | fill | +7.43 | [+7.02, +7.83] | 0.000 | yes |
| A (2026-05-01, calibration) | rl-mm | latency | -0.07 | [-0.59, +0.44] | 0.911 | no |
| A (2026-05-01, calibration) | rl-mm | impact | -3.29 | [-3.80, -2.78] | 0.000 | yes |
| B (2026-06-01, held-out) | mm(1/2=20) | fill | +24.92 | [+24.54, +25.28] | 0.000 | yes |
| B (2026-06-01, held-out) | mm(1/2=20) | latency | +0.31 | [-0.14, +0.74] | 0.231 | no |
| B (2026-06-01, held-out) | mm(1/2=20) | impact | -1.22 | [-1.71, -0.74] | 0.000 | yes |
| B (2026-06-01, held-out) | mm(1/2=40) | fill | +21.78 | [+21.35, +22.20] | 0.000 | yes |
| B (2026-06-01, held-out) | mm(1/2=40) | latency | +0.20 | [-0.19, +0.61] | 0.419 | no |
| B (2026-06-01, held-out) | mm(1/2=40) | impact | -0.53 | [-0.88, -0.14] | 0.015 | yes |
| B (2026-06-01, held-out) | mm(1/2=60) | fill | +14.53 | [+14.15, +14.89] | 0.000 | yes |
| B (2026-06-01, held-out) | mm(1/2=60) | latency | -0.22 | [-0.69, +0.25] | 0.455 | no |
| B (2026-06-01, held-out) | mm(1/2=60) | impact | -1.05 | [-1.61, -0.47] | 0.001 | yes |
| B (2026-06-01, held-out) | mm(1/2=80) | fill | +9.82 | [+9.41, +10.23] | 0.000 | yes |
| B (2026-06-01, held-out) | mm(1/2=80) | latency | -0.30 | [-0.78, +0.18] | 0.300 | no |
| B (2026-06-01, held-out) | mm(1/2=80) | impact | -0.58 | [-1.15, -0.02] | 0.068 | no |
| B (2026-06-01, held-out) | ofi-taker | fill | +0.00 | (deterministic) | 1.000 | no |
| B (2026-06-01, held-out) | ofi-taker | latency | +0.00 | (deterministic) | 1.000 | no |
| B (2026-06-01, held-out) | ofi-taker | impact | -2.16 | (deterministic) | 0.000 | yes |
| B (2026-06-01, held-out) | rl-mm | fill | +21.63 | [+21.20, +22.04] | 0.000 | yes |
| B (2026-06-01, held-out) | rl-mm | latency | -0.16 | [-0.68, +0.33] | 0.607 | no |
| B (2026-06-01, held-out) | rl-mm | impact | -1.68 | [-2.21, -1.18] | 0.000 | yes |

*CIs are a BCa bootstrap over simulator seeds on ONE day (seed-level Monte-Carlo, not a generalization CI); p-values Benjamini-Hochberg corrected across all component tests. At naive->+fill the naive arm is deterministic, so that CI is a one-sample CI on +fill. Deterministic effects (the taker) are exact.*
