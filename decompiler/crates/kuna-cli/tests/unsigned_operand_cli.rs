//! An unsigned operand makes the C expression unsigned, so a signed use of it needs a cast.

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
fn a_literal_too_large_for_int() {
    // unsigned long f(signed char b){ return (unsigned long)(long)(int)(0xffffffe8u-b)>>4; }
    let bytes = [
        0x40, 0x0f, 0xbe, 0xff, 0xb8, 0xe8, 0xff, 0xff, 0xff, 0x29, 0xf8, 0x48, 0x98, 0x48, 0xc1, 0xe8, 0x04,
        0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("(unsigned long)(int)(0xffffffe8 - "), "{code}");
    assert!(!code.contains("(long)(0xffffffe8"), "{code}");
}

#[test]
fn a_byte_swap() {
    // int f(unsigned x){ return (int)(__builtin_bswap32(x)+__builtin_bswap32(x))>>15; }
    let bytes = [
        0x89, 0xf8, 0x0f, 0xc8, 0x01, 0xc0, 0xc1, 0xf8, 0x0f, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("(int)(__builtin_bswap32(a0) * 2) >> 0xf"), "{code}");
}
