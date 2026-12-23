//! The upper three bytes of a shifted value are not shifted on their own.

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
fn a_byte_of_a_shifted_short_flipped() {
    // int b(short x){ return (unsigned)(int)x>>12^255; }
    let bytes = [
        0x0f, 0xbf, 0x44, 0x24, 0x04, 0xc1, 0xe8, 0x0c, 0x34, 0xff, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:32:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("return (unsigned int)a0 >> 0xc ^ 0xff;"), "{code}");
    assert!(!code.contains("CONCAT31"), "{code}");
    assert!(!code.contains("undefined3"), "{code}");
}
