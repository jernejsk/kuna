//! The least `int`, which C spells as an `unsigned int`.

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
fn a_shift_of_it_keeps_its_sign() {
    // long f(long x, unsigned char n) { return (int)(2147483648u << (n & 31)); }
    let bytes = [
        0x89, 0xf1, 0xb8, 0x00, 0x00, 0x00, 0x80, 0xd3, 0xe0, 0x48, 0x98, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("(int)0x80000000 << "), "{code}");
    assert!(!code.contains("-0x80000000"), "{code}");
}
