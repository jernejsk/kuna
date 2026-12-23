//! `structmerge object`: one record reaches every function that is handed it.

use crate::common;

fn decompile(value: &str) -> String {
    // top(p): f1(p); f2(p); f3(p); f4(p);   each stores what it reads in a register
    // f1: p[0], p[1]    f2: p[2], p[5]    f3: p[0], the halfword at 10, p[4]    f4: p[5]
    let words = [
        0x4604b510, 0xf80af000, 0xf0004620, 0x4620f80d, 0xf810f000, 0xf0004620, 0xbd10f815, 0x68416802,
        0x601a4b0a, 0x47706059, 0x69416882, 0x609a4b07, 0x477060d9, 0x89416802, 0x611a4b04, 0x69016159,
        0x47706159, 0x4b016942, 0x4770619a, 0x40020000,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--option", "structmerge", value, "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

#[test]
fn a_record_reaches_a_reader_of_one_member_and_one_of_half_a_member() {
    let on = decompile("object");
    assert_eq!(on.matches("(struct_3 *a0)").count(), 5, "{on}");
    assert!(on.contains("dat_40020018 = a0->field_0x14;"), "{on}");
    assert!(on.contains("((unsigned short *)&a0->field_0x8)[1]"), "{on}");
    let off = decompile("off");
    assert!(off.contains("struct_0") && off.contains("struct_1") && off.contains("struct_2"), "{off}");
}
