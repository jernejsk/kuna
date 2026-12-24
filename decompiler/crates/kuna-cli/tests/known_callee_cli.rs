//! What the callee's own code says about the registers around a call.

use crate::common;

fn decompile() -> String {
    // top(p): r3 = p[1]; leaf(p); return r3 * 3;           leaf: writes r1 and r2 only
    // pad(a): r1 = (u8)a; r0 = (s8)a; push {r3,lr}; bl two; return (short)r0;
    // one(p): r1 = 1; r0 = r1; *p = two(r0, r1);           two(a, b): return a * 5 ^ b;
    let words = [
        0x6843b510, 0xf804f000, 0x0043eb03, 0xbf00bd10, 0x4a0b6801, 0x47706011, 0xb240b2c1, 0xf000b508,
        0xb200f80b, 0xbf00bd08, 0x4604b510, 0x46082101, 0xf802f000, 0xbd106020, 0x0080eb00, 0x47704048,
        0x40020000,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--entry", "0x8018", "--entry", "0x8028", "--sleighpath",
        specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

fn body(code: &str, name: &str) -> String {
    let start = code.find(&format!("// Function: {name} ")).unwrap_or_else(|| panic!("{name}: {code}"));
    code[start..].split("\n}\n").next().unwrap().to_owned()
}

#[test]
fn a_scratch_register_the_callee_leaves_alone_keeps_its_value() {
    let code = decompile();
    let top = body(&code, "sub_8000");
    assert!(top.contains("(a0);") && top.contains("* 3;"), "{top}");
    assert!(top.contains("= a0->field_0x4;") || top.contains("= a0[1];"), "{top}");
}

#[test]
fn a_register_saved_for_alignment_is_no_fifth_argument() {
    let pad = body(&decompile(), "sub_8018");
    assert!(pad.contains("(char a0)") && pad.contains("((int)(signed char)a0,(unsigned char)a0)"), "{pad}");
}

#[test]
fn one_value_can_be_two_arguments() {
    let one = body(&decompile(), "sub_8028");
    assert!(one.contains("(1,1);"), "{one}");
}
