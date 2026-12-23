//! Divisions, remainders and bit counts in the forms gcc and clang give them.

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
fn a_reciprocal_of_65_bits() {
    // unsigned long f(unsigned long x) { return x % 7; }
    // unsigned long g(unsigned long x) { return x / 7; }
    let bytes = [
        0x48, 0xb8, 0x93, 0x24, 0x49, 0x92, 0x24, 0x49, 0x92, 0x24, 0x48, 0xf7, 0xe7, 0x48, 0x89, 0xf8, 0x48,
        0x29, 0xd0, 0x48, 0xd1, 0xe8, 0x48, 0x01, 0xd0, 0x48, 0xc1, 0xe8, 0x02, 0x48, 0x8d, 0x14, 0xc5, 0x00,
        0x00, 0x00, 0x00, 0x48, 0x29, 0xc2, 0x48, 0x89, 0xf8, 0x48, 0x29, 0xd0, 0xc3, 0x90, 0x48, 0xb8, 0x93,
        0x24, 0x49, 0x92, 0x24, 0x49, 0x92, 0x24, 0x48, 0xf7, 0xe7, 0x48, 0x29, 0xd7, 0x48, 0xd1, 0xef, 0x48,
        0x8d, 0x04, 0x3a, 0x48, 0xc1, 0xe8, 0x02, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10030",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("return a0 % 7;"), "{code}");
    let code = body(&output, 0x10030);
    assert!(code.contains("return a0 / 7;"), "{code}");
}

#[test]
fn the_bytes_of_a_population_count() {
    // int f(unsigned long x) { return __builtin_popcountl(x); }
    let bytes = [
        0x00, 0x00, 0x67, 0x9e, 0x00, 0x58, 0x20, 0x0e, 0x00, 0xb8, 0x31, 0x0e, 0x00, 0x00, 0x26, 0x1e, 0xc0,
        0x03, 0x5f, 0xd6,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "AARCH64:LE:64:v8A", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("return POPCOUNT(a0);"), "{code}");
}

#[test]
fn the_sign_of_a_value_read_from_a_part_of_it() {
    // long f(long x, unsigned short y) { int v = (short)x == 127 ? y : (int)x; return ~(x / 2) | v; }
    let bytes = [
        0x66, 0x83, 0xff, 0x7f, 0x48, 0x89, 0xf8, 0x0f, 0xb7, 0xf6, 0x0f, 0x45, 0xf7, 0x48, 0xc1, 0xe8, 0x3f,
        0x48, 0x01, 0xf8, 0x48, 0xd1, 0xf8, 0x48, 0x63, 0xf6, 0x48, 0xf7, 0xd0, 0x48, 0x09, 0xf0, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("a0 / 2"), "{code}");
    assert!(!code.contains("undefined6"), "{code}");
}
