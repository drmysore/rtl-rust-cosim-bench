# rtl-rust-cosim-bench

**Bit-Accurate Rust Low-Precision (OCP MXFP4 E2M1 + E8M0, FP8 E4M3FN) Reference Models, Synthesizable SystemVerilog RTL + SVA Assertions, and Differential Equivalence Fuzzing**

[![CI](https://github.com/drmysore/rtl-rust-cosim-bench/actions/workflows/ci.yml/badge.svg)](https://github.com/drmysore/rtl-rust-cosim-bench/actions)
[![Rust](https://img.shields.io/badge/Rust-zero--dep%20cosim-orange.svg)](src/)
[![SystemVerilog](https://img.shields.io/badge/RTL-SystemVerilog%20%2B%20SVA-blue.svg)](rtl/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

> **Scope note:** Built in **Rust** and **SystemVerilog/SVA** (matching my production systems & verification background). No invented Haskell claims — this repo focuses on exact low-precision AI datapath semantics, differential RTL equivalence checking, and corner-case dataset generation.

---

## Verified Differential Fuzz Results

Reproduce locally: `cargo test && cargo run --release`.

| Configuration | Vectors Tested | Mismatches | Max Abs Error | Max `|acc_x4|` |
|---|---:|---:|---:|---:|
| Clean 14-bit Signed RTL Model (`rtl/mxfp4_dot_pe.sv`) | `50,006` | **`0`** | `0.000e0` | `4,608` |
| Buggy 13-bit Wrap RTL Variant (intentional mutation) | `2,006` | **`3`** | — | `4,608` |

First counterexample caught by the fuzzer:
```text
tag=all_max_pos_6x6 int_acc=4608 scale_a=127 scale_b=127 gold=1152 dut=-896
```

## Layout

- [`src/lib.rs`](src/lib.rs) — Exact E2M1/E8M0 decoders, integer-scaled `x4` datapath model, IEEE-754 RNE FP8 `E4M3FN` quantizer, deterministic `xorshift64` differential fuzzer, and unit tests.
- [`src/main.rs`](src/main.rs) — CLI runner + `dump-edgecases` mode emitting Hugging Face-ready JSONL vectors.
- [`rtl/mxfp4_dot_pe.sv`](rtl/mxfp4_dot_pe.sv) — Synthesizable 32-lane MXFP4 dot-product PE with synchronous active-low reset (`rst_n`) and 14-bit accumulator width.
- [`sva/mxfp4_dot_pe_sva.sv`](sva/mxfp4_dot_pe_sva.sv) — Bindable SystemVerilog Assertions (`a_reset_clears`, `a_acc_range_bound`, `a_nan_propagation`) for SymbiYosys / JasperGold / VC Formal.

## Quickstart

```bash
cargo test
cargo run --release
cargo run --release -- dump-edgecases > edgecases.jsonl
```
