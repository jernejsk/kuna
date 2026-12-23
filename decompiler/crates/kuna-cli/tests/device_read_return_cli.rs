//! What a device register held before a write is a return value only on its own.

use crate::common;

#[test]
fn a_value_read_before_a_write_does_not_widen_the_return() {
    // r3 = 0x40020000 and r2 = 0 in all of them.
    // a: r0 = ldr [r3,#16] ^ 1; ldrb r1,[r3,#5]; strb r2,[r3,#5]; bx lr
    // b: ldrb r0,[r3,#4]; strb r2,[r3,#4]; ldrb r1,[r3,#5]; strb r2,[r3,#5]; bx lr
    // c: ldr r0,[r3]; ldr r1,[r3,#4]; bx lr
    // d: ldr r0,[r3,#8]; str r2,[r3,#8]; bx lr
    let words = [
        0x69184b0c, 0x0001f080, 0x79592200, 0x4770715a, 0x22004b08, 0x711a7918, 0x715a7959, 0xbf004770,
        0x68184b04, 0x47706859, 0x22004b02, 0x609a6898, 0x00004770, 0x40020000,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--entry", "0x8010", "--entry", "0x8020", "--entry", "0x8028",
        "--assert", "readonly 0x8000+0x40", "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    for header in
        ["unsigned int sub_8000(void)", "void sub_8010(void)", "unsigned long long sub_8020(void)", "unsigned int sub_8028(void)"]
    {
        assert!(stdout.contains(header), "{header}: {stdout}");
    }
}
