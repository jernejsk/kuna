//! A returned value whose low word a call writes.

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
fn a_word_written_into_a_wider_result() {
    // unsigned ext(unsigned); int pc(unsigned);
    // int f(int x) { return (short)x != 23 ? pc(ext(x)) : ~(x % 8); }
    let bytes = [
        0x66, 0x83, 0xff, 0x17, 0x74, 0x0e, 0x50, 0xe8, 0xf4, 0x1f, 0x00, 0x00, 0x5a, 0x89, 0xc7, 0xe9, 0xfc,
        0x1f, 0x00, 0x00, 0x89, 0xf8, 0xb9, 0x08, 0x00, 0x00, 0x00, 0x99, 0xf7, 0xf9, 0x89, 0xd0, 0xf7, 0xd0,
        0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(!code.contains("v1_1"), "{code}");
}
