//! What a caller does with a result beyond the word its callee returns.

use crate::common;

fn decompile(bytes: &[u8], options: &[&str]) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec!["decompile-all", image.path().to_str().unwrap(), "--sleighpath", specs.to_str().unwrap()];
    args.extend(options);
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

fn body(output: &str, entry: u32) -> &str {
    let start = output.find(&format!(" @ {entry:#x}")).unwrap_or_else(|| panic!("{entry:#x}: {output}"));
    output[start..].split("\n}\n").next().unwrap()
}

#[test]
fn a_byte_read_as_a_zero_extended_short() {
    // #define N __attribute__((noinline))
    // unsigned ext(unsigned);
    // N unsigned short g(unsigned char x) { return x; }
    // N unsigned f(unsigned x) { return g(ext(x)); }
    let bytes = [
        0x40, 0x0f, 0xb6, 0xc7, 0xc3, 0x66, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x48,
        0x83, 0xec, 0x08, 0xe8, 0xe7, 0x1f, 0x00, 0x00, 0x0f, 0xb6, 0xf8, 0xe8, 0xdf, 0xff, 0xff, 0xff, 0x48,
        0x83, 0xc4, 0x08, 0x0f, 0xb7, 0xc0, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10010",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("unsigned char sub_10000("), "{code}");
}

#[test]
fn a_result_shifted_past_its_width() {
    // #define N __attribute__((noinline))
    // N int g(int a) { return a * 3; }
    // N int f(int x) { return (int)((unsigned)g(x) << 7) >> 9; }
    let bytes = [
        0x00, 0x04, 0x00, 0x0b, 0xc0, 0x03, 0x5f, 0xd6, 0x1f, 0x20, 0x03, 0xd5, 0x1f, 0x20, 0x03, 0xd5, 0xfd,
        0x7b, 0xbf, 0xa9, 0xfd, 0x03, 0x00, 0x91, 0xfa, 0xff, 0xff, 0x97, 0x00, 0x60, 0x42, 0x93, 0xfd, 0x7b,
        0xc1, 0xa8, 0xc0, 0x03, 0x5f, 0xd6,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "AARCH64:LE:64:v8A", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10010",
    ]);
    let code = body(&output, 0x10010);
    assert!(code.contains("(long)sub_10000(a0) << 0x27"), "{code}");
}
