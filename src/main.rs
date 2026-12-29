use std::env;
use rtl_rust_cosim_bench::{decode_e2m1_signed_x2, decode_e4m3fn, quantize_fp8_e4m3fn_rne, ref_mxfp4_dot32, rtl_model_mxfp4_dot32, run_differential_suite, Rng};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("dump-edgecases") {
        // Emits JSONL corner-case dataset suitable for Hugging Face Hub publication.
        let mut rng = Rng(0x2026_1228_CAFE_BABE);
        let cases: Vec<(&str, [u8; 32], [u8; 32], u8, u8)> = vec![
            ("max_pos_overflow_probe", [0x07; 32], [0x07; 32], 127, 127),
            ("max_neg_overflow_probe", [0x0F; 32], [0x07; 32], 127, 127),
            ("exact_zero_block", [0x00; 32], [0x07; 32], 127, 127),
            ("subnormal_e2m1_pair", [0x01; 32], [0x01; 32], 112, 112),
            ("nan_e8m0_scale", [0x03; 32], [0x05; 32], 0xFF, 127),
        ];
        for (name, a, b, sa, sb) in cases {
            let gold = ref_mxfp4_dot32(&a, &b, sa, sb);
            let (int_acc, rtl_val) = rtl_model_mxfp4_dot32(&a, &b, sa, sb);
            println!(
                "{{\"case_id\":\"{}\",\"split\":\"corner\",\"scale_a_e8m0\":{},\"scale_b_e8m0\":{},\"int_acc_x4\":{},\"gold_fp32\":{},\"rtl_fp32\":{},\"a_e2m1\":{:?},\"b_e2m1\":{:?}}}",
                name, sa, sb, int_acc,
                if gold.is_nan() { "\"NaN\"".to_string() } else { format!("{:.6}", gold) },
                if rtl_val.is_nan() { "\"NaN\"".to_string() } else { format!("{:.6}", rtl_val) },
                a, b
            );
        }
        for i in 0..95 {
            let mut a = [0u8; 32];
            let mut b = [0u8; 32];
            for j in 0..32 {
                a[j] = rng.next_e2m1();
                b[j] = rng.next_e2m1();
            }
            let sa = 115 + (rng.next_u64() % 24) as u8;
            let sb = 115 + (rng.next_u64() % 24) as u8;
            let gold = ref_mxfp4_dot32(&a, &b, sa, sb);
            let (int_acc, rtl_val) = rtl_model_mxfp4_dot32(&a, &b, sa, sb);
            let _ = decode_e2m1_signed_x2(a[0]);
            println!(
                "{{\"case_id\":\"fuzz_{:03}\",\"split\":\"fuzz\",\"scale_a_e8m0\":{},\"scale_b_e8m0\":{},\"int_acc_x4\":{},\"gold_fp32\":{:.6},\"rtl_fp32\":{:.6},\"a_e2m1\":{:?},\"b_e2m1\":{:?}}}",
                i, sa, sb, int_acc, gold, rtl_val, a, b
            );
        }
        // Also emit FP8 RNE boundary check line to stderr-free summary if requested
        let _ = decode_e4m3fn(quantize_fp8_e4m3fn_rne(448.0));
        return;
    }

    let clean = run_differential_suite(0xC051_B34C, 50_000, false);
    let buggy = run_differential_suite(0xC051_B34C, 2_000, true);
    println!("{{");
    println!("  \"clean_14bit_rtl\": {{ \"vectors\": {}, \"mismatches\": {}, \"max_abs_err\": {:.3e}, \"max_int_acc_x4\": {} }},", clean.vectors_tested, clean.mismatches, clean.max_abs_err, clean.max_int_acc_seen);
    println!("  \"buggy_13bit_wrap_rtl\": {{ \"vectors\": {}, \"mismatches\": {}, \"first_cex\": {:?} }}", buggy.vectors_tested, buggy.mismatches, buggy.first_cex.unwrap_or_default());
    println!("}}");
}
