//! A register that is written for a call is an argument of it.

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
fn a_stored_value_is_passed_as_well() {
    // void e(int);
    // void f(int *p, int a) { int v = a * 5; p[1] = v; e(v); }
    // void g(int *p) { p[1] = 77; e(77); }
    let bytes = [
        0x00, 0x30, 0xa0, 0xe1, 0x01, 0x01, 0x81, 0xe0, 0x04, 0x00, 0x83, 0xe5, 0xfb, 0x07, 0x00, 0xea, 0x00,
        0x30, 0xa0, 0xe1, 0x4d, 0x00, 0xa0, 0xe3, 0x04, 0x00, 0x83, 0xe5, 0xf7, 0x07, 0x00, 0xea,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "arm", "--entry",
        "0x10000", "--entry", "0x10010", "--define-function", "0x12000=e",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("e(a1 * 5)"), "{code}");
    let code = body(&output, 0x10010);
    assert!(code.contains("e(0x4d)"), "{code}");
}

#[test]
fn a_register_moved_away_makes_room_for_one() {
    // void e(int);
    // void f(int *p, int a) { p[1] = 77; e(77); }
    let bytes = [
        0xe1, 0x03, 0x00, 0xaa, 0xa0, 0x09, 0x80, 0x52, 0x20, 0x04, 0x00, 0xb9, 0xfd, 0x07, 0x00, 0x14,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "AARCH64:LE:64:v8A", "--base", "0x10000", "--entry", "0x10000",
        "--define-function", "0x12000=e",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("e(0x4d)"), "{code}");
}
