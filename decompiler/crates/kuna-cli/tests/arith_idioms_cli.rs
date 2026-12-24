//! Reciprocal multiplications and bit tests the compiler wrote for `/`, `%` and `&`.
//! Raw code words, so no toolchain is needed; the source is above each.

use serde_json::Value;

use crate::common;

fn code(bytes: &[u8], target: &str, more: &[&str]) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec![
        "decompile-all", image.path().to_str().unwrap(), "--json", "--mode", "reliable", "--raw-image",
        "--target", target, "--base", "0x10000", "--entry", "0x10000", "--sleighpath", specs.to_str().unwrap(),
    ];
    args.extend_from_slice(more);
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    let output: Value = serde_json::from_str(&stdout).unwrap();
    output["functions"][0]["code"].as_str().unwrap().to_owned()
}

fn a32(words: &[u32]) -> String {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    code(&bytes, "ARM:LE:32:v7:default", &["--isa", "arm"])
}

fn thumb(words: &[u32]) -> String {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    code(&bytes, "ARM:LE:32:v7:default", &["--isa", "thumb"])
}

fn x64(bytes: &[u8]) -> String {
    code(bytes, "x86:LE:64:default:gcc", &[])
}

#[test]
fn a_multiplication_by_an_inverse_is_a_divisibility_test() {
    // int f(unsigned a) { return a % 10 == 0; }
    let unsigned = a32(&[
        0xe30c2ccd, 0xe34c2ccc, 0xe3093999, 0xe3413999, 0xe0000092, 0xe15300e0, 0x23a00001, 0x33a00000, 0xe12fff1e,
    ]);
    assert!(unsigned.contains("a0 % 10 == 0"), "{unsigned}");
    // int f(int a) { return a % 6 == 0; }
    let signed = a32(&[
        0xe30a2aab, 0xe34a2aaa, 0xe30a3aaa, 0xe3423aaa, 0xe0203092, 0xe15300e0, 0x23a00001, 0x33a00000, 0xe12fff1e,
    ]);
    assert!(signed.contains("return a0 % 6 == 0;"), "{signed}");
}

#[test]
fn the_low_word_of_a_reciprocal_product_is_not_returned() {
    // unsigned f(unsigned a) { return a % 10; }   umull r1,r3,r3,r0 leaves r1
    let code = a32(&[0xe30c3ccd, 0xe34c3ccc, 0xe3a0200a, 0xe0831093, 0xe1a031a3, 0xe0600392, 0xe12fff1e]);
    assert!(code.contains("return a0 % 10;") && !code.contains("CONCAT"), "{code}");
}

#[test]
fn a_masked_high_half_is_part_of_the_remainder() {
    // unsigned long f(unsigned long x) { return x % 5; }   x - ((hi & ~3) + (hi >> 2)), hi = x / 1.25
    let code = x64(&[
        0x48, 0xb8, 0xcd, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0x48, 0xf7, 0xe7, 0x48, 0x89, 0xd0, 0x48,
        0x83, 0xe2, 0xfc, 0x48, 0xc1, 0xe8, 0x02, 0x48, 0x01, 0xc2, 0x48, 0x89, 0xf8, 0x48, 0x29, 0xd0, 0xc3,
    ]);
    assert!(code.contains("return a0 % 5;"), "{code}");
}

#[test]
fn a_quotient_of_a_quotient_leaves_a_remainder() {
    // unsigned f(unsigned s) { return s / 10 % 6; }
    let code = a32(&[
        0xe30c2ccd, 0xe34c2ccc, 0xe30a3aab, 0xe34a3aaa, 0xe3a01006, 0xe0802092, 0xe1a001a0, 0xe0832093, 0xe1a03123,
        0xe0600391, 0xe12fff1e,
    ]);
    assert!(code.contains("return (a0 / 10) % 6;"), "{code}");
}

#[test]
fn clang_divides_in_the_high_half_and_rounds_with_a_mask() {
    // unsigned f(unsigned a) { return a / 7; }   movabs $0x24924924a0000000,%rcx; mul %rcx
    let seven = x64(&[
        0x89, 0xf8, 0x48, 0xb9, 0, 0, 0, 0xa0, 0x24, 0x49, 0x92, 0x24, 0x48, 0xf7, 0xe1, 0x48, 0x89, 0xd0, 0xc3,
    ]);
    assert!(seven.contains("return a0 / 7;"), "{seven}");
    // unsigned long g(unsigned long a) { return a % 10; }   and $-2,%rdx; lea (%rdx,%rdx,4)
    let ten = x64(&[
        0x48, 0xb9, 0xcd, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0x48, 0x89, 0xf8, 0x48, 0xf7, 0xe1, 0x48, 0xc1,
        0xea, 0x02, 0x48, 0x83, 0xe2, 0xfe, 0x48, 0x8d, 0x04, 0x92, 0x48, 0x29, 0xc7, 0x48, 0x89, 0xf8, 0xc3,
    ]);
    assert!(ten.contains("return a0 % 10;"), "{ten}");
}

#[test]
fn a_bit_shifted_into_the_sign_is_tested_in_place() {
    // lsls r3,r0,#21; ite mi; movmi r0,#1; movpl r0,#2; bx lr
    let code = thumb(&[0xbf4c0543, 0x20022001, 0xbf004770]);
    assert!(code.contains("a0 & 0x400") && !code.contains("<<"), "{code}");
}

#[test]
fn an_arithmetic_shift_by_the_whole_width_is_the_sign() {
    // and.w r0,r0,r1,asr #32; bx lr
    let code = thumb(&[0x0021ea00, 0xbf004770]);
    assert!(code.contains(">> 0x1f") && !code.contains("0x20"), "{code}");
}
