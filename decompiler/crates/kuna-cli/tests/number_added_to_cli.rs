//! A byte that a function adds to is no bool.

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
fn a_byte_passed_for_a_bool_and_added_to() {
    // extern unsigned ext1(unsigned);
    // __attribute__((noinline)) int t(unsigned char x){ return x ? ext1(3) : 4; }
    // unsigned g(unsigned char x){ t(x); return x-4; }
    let bytes = [
        0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x10, 0x89, 0xf8, 0x88, 0x45, 0xfc, 0x80, 0x7d, 0xfc, 0x00,
        0x74, 0x0c, 0xbf, 0x03, 0x00, 0x00, 0x00, 0xe8, 0xe3, 0x1f, 0x00, 0x00, 0xeb, 0x05, 0xb8, 0x04, 0x00,
        0x00, 0x00, 0xc9, 0xc3, 0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x10, 0x89, 0xf8, 0x88, 0x45, 0xfc,
        0x0f, 0xb6, 0x45, 0xfc, 0x89, 0xc7, 0xe8, 0xc2, 0xff, 0xff, 0xff, 0x0f, 0xb6, 0x45, 0xfc, 0x83, 0xe8,
        0x04, 0xc9, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10026",
    ]);
    let code = body(&output, 0x10026);
    assert!(code.contains("unsigned char a0"), "{code}");
    assert!(!code.contains("bool a0"), "{code}");
}
