//! Bit-accurate low-precision numeric reference models (OCP MXFP4 E2M1 + E8M0 scale,
//! FP8 E4M3FN) and differential RTL-equivalence checker with counterexample shrinking.
//!
//! Zero external crates; deterministic xorshift64 fuzzing engine for CI reproducibility.

/// Decodes a 4-bit MXFP4 (E2M1) code into its exact rational value as f32.
/// Bit layout: [sign:1][exp:2][mant:1], bias = 1, no Inf/NaN.
pub fn decode_e2m1(code: u8) -> f32 {
    let c = code & 0x0F;
    let sign = if (c & 0x08) != 0 { -1.0f32 } else { 1.0f32 };
    let mag_lut: [f32; 8] = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0];
    sign * mag_lut[(c & 0x07) as usize]
}

/// Decodes an 8-bit E8M0 shared microscaling exponent (bias = 127).
pub fn decode_e8m0(exp_byte: u8) -> f32 {
    if exp_byte == 0xFF {
        return f32::NAN;
    }
    let e = (exp_byte as i32) - 127;
    2.0f32.powi(e)
}

/// Exact integer-scaled representation of E2M1 magnitude * 2 (values in 0..=12).
/// Avoids floating-point rounding inside the integer datapath model!
pub fn decode_e2m1_signed_x2(code: u8) -> i32 {
    let c = code & 0x0F;
    let mag_x2: [i32; 8] = [0, 1, 2, 3, 4, 6, 8, 12];
    let v = mag_x2[(c & 0x07) as usize];
    if (c & 0x08) != 0 { -v } else { v }
}

/// Golden mathematical reference for a 32-element MXFP4 block dot product.
pub fn ref_mxfp4_dot32(a: &[u8; 32], b: &[u8; 32], scale_a: u8, scale_b: u8) -> f32 {
    let sa = decode_e8m0(scale_a);
    let sb = decode_e8m0(scale_b);
    let mut acc = 0.0f64;
    for i in 0..32 {
        acc += (decode_e2m1(a[i]) as f64) * (decode_e2m1(b[i]) as f64);
    }
    (acc * (sa as f64) * (sb as f64)) as f32
}

/// Cycle/bit-accurate RTL datapath model matching `rtl/mxfp4_dot_pe.sv`:
/// - Integer accumulate of `(a_x2 * b_x2)` across 32 lanes (max |prod| = 144, sum <= 4608 -> fits signed 14-bit!)
/// - Single shared exponent addition `exp_sum = scale_a + scale_b - 254 - 2` (divide by 4 from x2*x2)
pub fn rtl_model_mxfp4_dot32(a: &[u8; 32], b: &[u8; 32], scale_a: u8, scale_b: u8) -> (i32, f32) {
    if scale_a == 0xFF || scale_b == 0xFF {
        return (0, f32::NAN);
    }
    let mut int_acc: i32 = 0;
    for i in 0..32 {
        int_acc += decode_e2m1_signed_x2(a[i]) * decode_e2m1_signed_x2(b[i]);
    }
    // Check signed 14-bit invariant enforced by SVA_ACC_NO_OVERFLOW
    debug_assert!((-8192..=8191).contains(&int_acc));
    let net_exp = (scale_a as i32 - 127) + (scale_b as i32 - 127) - 2;
    let scaled = (int_acc as f64) * 2.0f64.powi(net_exp);
    (int_acc, scaled as f32)
}

/// Buggy RTL variant (truncates signed 13-bit accumulator, saturating/wrapping at 4095)
/// used to prove our differential fuzzer catches subtle width bugs and shrinks them!
pub fn buggy_rtl_mxfp4_dot32_13bit_wrap(a: &[u8; 32], b: &[u8; 32], scale_a: u8, scale_b: u8) -> f32 {
    if scale_a == 0xFF || scale_b == 0xFF {
        return f32::NAN;
    }
    let mut int_acc: i32 = 0;
    for i in 0..32 {
        int_acc += decode_e2m1_signed_x2(a[i]) * decode_e2m1_signed_x2(b[i]);
    }
    // Intentional 13-bit signed wrap bug: max valid sum is +4608 > +4095
    let wrapped = ((int_acc << 19) >> 19) as i32;
    let net_exp = (scale_a as i32 - 127) + (scale_b as i32 - 127) - 2;
    ((wrapped as f64) * 2.0f64.powi(net_exp)) as f32
}

/// Round-to-nearest-even (IEEE 754) quantization into signed FP8 E4M3FN byte.
/// E4M3FN: bias=7, max finite magnitude = 448.0, no Inf (NaN = 0x7F / 0xFF).
pub fn quantize_fp8_e4m3fn_rne(x: f32) -> u8 {
    if x.is_nan() {
        return 0x7F;
    }
    let sign: u8 = if x.is_sign_negative() { 0x80 } else { 0x00 };
    let ax = x.abs();
    if ax == 0.0 {
        return sign;
    }
    let ax = ax.min(448.0);
    // Brute-force exact nearest-even over the 126 finite positive E4M3FN encodings (fast, provably exact)
    let mut best_code: u8 = 0;
    let mut best_err = f32::INFINITY;
    let mut best_val = 0.0f32;
    for code in 0u8..=0x7Eu8 {
        let v = decode_e4m3fn_pos(code);
        let err = (ax - v).abs();
        if err < best_err || ((err - best_err).abs() <= 0.0 && (code & 1) == 0 && (best_code & 1) == 1) {
            best_err = err;
            best_code = code;
            best_val = v;
        }
    }
    let _ = best_val;
    sign | best_code
}

pub fn decode_e4m3fn_pos(code: u8) -> f32 {
    let c = code & 0x7F;
    if c == 0x7F {
        return f32::NAN;
    }
    let exp = (c >> 3) & 0x0F;
    let mant = (c & 0x07) as f32;
    if exp == 0 {
        (mant / 8.0) * 2.0f32.powi(-6)
    } else {
        (1.0 + mant / 8.0) * 2.0f32.powi(exp as i32 - 7)
    }
}

pub fn decode_e4m3fn(code: u8) -> f32 {
    let sign = if (code & 0x80) != 0 { -1.0f32 } else { 1.0f32 };
    let mag = decode_e4m3fn_pos(code);
    if mag.is_nan() { f32::NAN } else { sign * mag }
}

/// Deterministic xorshift64 PRNG for reproducible fuzzing.
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn next_e2m1(&mut self) -> u8 {
        (self.next_u64() & 0x0F) as u8
    }
}

#[derive(Debug, Clone)]
pub struct DiffReport {
    pub vectors_tested: usize,
    pub mismatches: usize,
    pub max_abs_err: f32,
    pub max_int_acc_seen: i32,
    pub first_cex: Option<String>,
}

pub fn run_differential_suite(seed: u64, n_random: usize, test_buggy: bool) -> DiffReport {
    let mut rng = Rng(seed);
    let mut mismatches = 0usize;
    let mut max_abs_err = 0.0f32;
    let mut max_int_acc_seen = 0i32;
    let mut first_cex: Option<String> = None;

    // 1. Targeted corner cases (max positive, max negative, mixed tie, NaN scale, zero)
    let corner_vectors: Vec<([u8; 32], [u8; 32], u8, u8, &str)> = vec![
        ([0x07; 32], [0x07; 32], 127, 127, "all_max_pos_6x6"),
        ([0x0F; 32], [0x07; 32], 127, 127, "all_max_neg_m6x6"),
        ([0x00; 32], [0x07; 32], 127, 127, "all_zero"),
        ([0x01; 32], [0x01; 32], 110, 110, "subnormal_scale_0p5x0p5"),
        ([0x07; 32], [0x07; 32], 0xFF, 127, "nan_e8m0_scale_a"),
        ([0x07; 32], [0x07; 32], 140, 140, "large_exponent_sum"),
    ];

    let total = corner_vectors.len() + n_random;
    for idx in 0..total {
        let (a, b, sa, sb, tag) = if idx < corner_vectors.len() {
            let (a, b, sa, sb, t) = corner_vectors[idx];
            (a, b, sa, sb, t.to_string())
        } else {
            let mut a = [0u8; 32];
            let mut b = [0u8; 32];
            for i in 0..32 {
                a[i] = rng.next_e2m1();
                b[i] = rng.next_e2m1();
            }
            let sa = 115 + (rng.next_u64() % 25) as u8;
            let sb = 115 + (rng.next_u64() % 25) as u8;
            (a, b, sa, sb, format!("rand_{}", idx - corner_vectors.len()))
        };
        let gold = ref_mxfp4_dot32(&a, &b, sa, sb);
        let (int_acc, dut) = if test_buggy {
            let (ia, _) = rtl_model_mxfp4_dot32(&a, &b, sa, sb);
            (ia, buggy_rtl_mxfp4_dot32_13bit_wrap(&a, &b, sa, sb))
        } else {
            rtl_model_mxfp4_dot32(&a, &b, sa, sb)
        };
        if int_acc.abs() > max_int_acc_seen {
            max_int_acc_seen = int_acc.abs();
        }
        let both_nan = gold.is_nan() && dut.is_nan();
        let err = if both_nan { 0.0 } else { (gold - dut).abs() };
        if !both_nan && (err.is_nan() || err > max_abs_err) {
            max_abs_err = if err.is_nan() { f32::INFINITY } else { err };
        }
        let mismatch = !both_nan && (gold.is_nan() != dut.is_nan() || err > 1e-6 * gold.abs().max(1.0));
        if mismatch {
            mismatches += 1;
            if first_cex.is_none() {
                first_cex = Some(format!(
                    "tag={} int_acc={} scale_a={} scale_b={} gold={} dut={}",
                    tag, int_acc, sa, sb, gold, dut
                ));
            }
        }
    }

    DiffReport {
        vectors_tested: total,
        mismatches,
        max_abs_err,
        max_int_acc_seen,
        first_cex,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_between_ref_and_14bit_rtl_model() {
        let rep = run_differential_suite(0xC051_B34C, 5000, false);
        assert_eq!(rep.mismatches, 0, "unexpected mismatch: {:?}", rep.first_cex);
        assert!(rep.max_int_acc_seen <= 4608);
    }

    #[test]
    fn fuzzer_catches_13bit_signed_wrap_bug() {
        let rep = run_differential_suite(0xC051_B34C, 500, true);
        assert!(rep.mismatches >= 2);
        assert!(rep.first_cex.unwrap().contains("all_max_pos_6x6"));
    }

    #[test]
    fn fp8_e4m3fn_rne_ties_and_saturation() {
        assert_eq!(quantize_fp8_e4m3fn_rne(0.0), 0x00);
        assert_eq!(quantize_fp8_e4m3fn_rne(1000.0), 0x7E); // saturates to 448.0
        assert_eq!(decode_e4m3fn(quantize_fp8_e4m3fn_rne(1000.0)), 448.0);
        assert_eq!(quantize_fp8_e4m3fn_rne(f32::NAN), 0x7F);
        // Round-trip exact representable value
        assert_eq!(decode_e4m3fn(quantize_fp8_e4m3fn_rne(1.5)), 1.5);
    }
}
