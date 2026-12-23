//! `loopindex`: a loop whose pointer walks one array and indexes another counts its turns.

use crate::common;

fn decompile(option: &str) -> String {
    // f(t): r3 = 0x40020000; do { *r3 = *(t + r3 - 0x40020000); r3 += 4 } while (r3 != 0x4002006c)
    // g(s): char t[0x70]; h(t, s, 0x6c); the same loop over t + 4, while (r3 < 0x4002006c)
    let words = [
        0x49074b06, 0x4280f1a3, 0x3200f5a2, 0xf8435882, 0x428b2b04, 0x4770d1f6, 0x0000bf00, 0x40020000,
        0x4002006c, 0xb09cb510, 0x46684601, 0xf000226c, 0x4b08f80f, 0xaa014908, 0xf1a2441a, 0xf5a24280,
        0x68123200, 0x2b04f843, 0xd3f4428b, 0xbd10b01c, 0x0000e7fe, 0x40020000, 0x4002006c,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--entry", "0x8024", "--option", "loopindex", option,
        "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

#[test]
fn a_register_pointer_that_also_indexes_a_table_counts() {
    let on = decompile("on");
    assert!(on.contains("for (v1 = 0; v1 != 0x1b; v1++) {"), "{on}");
    assert!(on.contains("((unsigned int *)0x40020000)[v1] = ((unsigned int *)a0)[v1];"), "{on}");
    let off = decompile("off");
    assert!(off.contains("(a0 - 0x40020000)"), "{off}");
}
