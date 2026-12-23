//! A bit count of a value narrower than `int` counts the bits of that value.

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
fn the_set_bits_of_a_signed_byte_are_eight_at_most() {
    // sxtb w0,w0; fmov s0,w0; cnt v0.8b,v0.8b; addv b0,v0.8b; umov w0,v0.b[0]; ret
    let words = [0x13001c00_u32, 0x1e270000, 0x0e205800, 0x0e31b800, 0x0e013c00, 0xd65f03c0];
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let code = decompile(&bytes, "AARCH64:LE:64:v8A", &[]);
    assert!(code.contains("POPCOUNT((unsigned char)"), "{code}");
}
