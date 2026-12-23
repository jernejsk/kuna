//! Three arguments that a function only passes on do not hide the fourth it computes.

use crate::common;

#[test]
fn a_computed_argument_behind_three_untouched_ones_is_passed() {
    // f(a, b, p): p[3] = four(a, b, p, a + 7);   nothing sets r0, r1 and r2
    // four(a, b, p, y): return a + *p * y;
    let words = [
        0x4614b510, 0xf0001dc3, 0x60e0f80b, 0xbf00bd10, 0x4614b510, 0xf8d41dc3, 0x47e0c000, 0xbd1060e0,
        0xfb026812, 0x47700003,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    assert!(stdout.contains("(a0,a1,a2,a0 + 7);"), "{stdout}");
}
