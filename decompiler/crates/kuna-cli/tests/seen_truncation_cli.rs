//! A truncation that narrowing meets a second time reads the narrow value.

use crate::common;

fn decompile(bytes: &[u8], target: &str, more: &[&str]) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec![
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", target, "--base", "0x10000",
        "--entry", "0x10000", "--sleighpath", specs.to_str().unwrap(),
    ];
    args.extend_from_slice(more);
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

#[test]
fn a_sign_extended_sum_of_a_masked_parameter_reads_the_parameter() {
    // and w1,w1,#0xff; add w2,w1,#3; sxtb w2,w2; cmp w0,#7; csinv w2,w2,wzr,eq;
    // add w1,w2,w1; sxtb w1,w1; mov w0,w1; ret
    let words = [
        0x12001c21_u32, 0x11000c22, 0x13001c42, 0x71001c1f, 0x5a9f0042, 0x0b010041, 0x13001c21, 0x2a0103e0, 0xd65f03c0,
    ];
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let code = decompile(&bytes, "AARCH64:LE:64:v8A", &[]);
    assert!(code.contains("= a1 + ") && code.contains("+ a1)"), "{code}");
}
