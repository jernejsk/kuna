//! The upper part of a scratch register at entry is no parameter.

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
fn a_byte_result_computed_in_a_whole_register() {
    // unsigned char f(unsigned char x) { return x > 10 ? 0 : 8; }
    // unsigned short g(signed char x) { return 4 - x; }
    let bytes = [
        0x80, 0x7c, 0x24, 0x04, 0x0a, 0x0f, 0x96, 0xc0, 0xc1, 0xe0, 0x03, 0xc3, 0x8d, 0x74, 0x26, 0x00, 0x66,
        0x0f, 0xbe, 0x54, 0x24, 0x04, 0xb8, 0x04, 0x00, 0x00, 0x00, 0x29, 0xd0, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:32:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10010",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("(unsigned char a0)"), "{code}");
    assert!(code.contains("if (a0 <= 10)"), "{code}");
    assert!(!code.contains("CONCAT"), "{code}");
    let code = body(&output, 0x10010);
    assert!(code.contains("(char a0)"), "{code}");
    assert!(!code.contains("a1"), "{code}");
}
