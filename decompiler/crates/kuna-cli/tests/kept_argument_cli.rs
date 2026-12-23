//! gcc's `-fipa-ra` keeps a value in `r0` over a call that never writes it.

use crate::common;

#[test]
fn a_call_that_leaves_r0_alone_returns_nothing_and_hands_it_on() {
    // top(p): r4 = p; leaf(p); jump(p); last(p); return *r4;   r0 is loaded once
    // leaf: writes r1-r3 and two registers    jump: a tbb of four cases, r1-r3 only    last: r1, r3
    let words = [
        0x4604b510, 0xf806f000, 0xf80af000, 0xf81cf000, 0xbd106820, 0x68826841, 0x60194b0d, 0x4770605a,
        0x4a0b68c3, 0xd80e2b03, 0xf003e8df, 0x0b080502, 0x60912107, 0x21094770, 0x477060d1, 0x61116901,
        0x69414770, 0x47706151, 0x4b016981, 0x47706199, 0x40020000,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    let top = stdout.split("// Function:").nth(1).unwrap();
    assert_eq!(top.matches("a0);").count(), 3, "{stdout}");
    assert!(top.contains("return *a0;") || top.contains("return a0->field_0x0;"), "{stdout}");
}
