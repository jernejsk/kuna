//! Results whose printed C has to keep every value the machine code gives.

use crate::common;

fn body(name: &str) -> String {
    // f(short a): return (char)a ? 21 : a > 127;        h(short a): return -(short)-a;
    // g(a, p): *p = (int)c(a) >> 25;                   c lies outside the image
    let bytes: &[u8] = &[
        0xb8, 0x15, 0x00, 0x00, 0x00, 0x40, 0x84, 0xff, 0x75, 0x09, 0x31, 0xc0, 0x66, 0x83, 0xff, 0x7f, 0x0f,
        0x9f, 0xc0, 0xc3, 0x66, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x90, 0x89, 0xf8,
        0xf7, 0xd8, 0x98, 0xf7, 0xd8, 0xc3, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x53, 0x48, 0x89,
        0xf3, 0xe8, 0xc7, 0x1f, 0x00, 0x00, 0xc1, 0xf8, 0x19, 0x88, 0x03, 0x5b, 0xc3,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "x86:LE:64:default:gcc", "--base",
        "0x10000", "--entry", "0x10000", "--entry", "0x10020", "--entry", "0x10030", "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    let start = stdout.find(&format!("// Function: {name} ")).unwrap_or_else(|| panic!("{name}: {stdout}"));
    stdout[start..].split("\n}\n").next().unwrap().to_owned()
}

#[test]
fn a_function_that_also_returns_a_number_returns_no_bool() {
    let f = body("sub_10000");
    assert!(f.contains("return 0x15;") && !f.contains("bool"), "{f}");
}

#[test]
fn the_negative_of_a_short_is_cut_to_a_short() {
    // -32768 negated is 32768, which is -32768 again as a short.
    let h = body("sub_10020");
    assert!(h.contains("(short)-a0"), "{h}");
}

#[test]
fn a_call_whose_top_byte_is_used_keeps_its_result() {
    let g = body("sub_10030");
    assert!(g.contains("(int)sub_12000() >> 0x19"), "{g}");
}
