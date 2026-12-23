//! `naturalops`: operators in the order C is written, named byte swaps, joined
//! register accesses.

use serde_json::Value;

use crate::common;

fn thumb(words: &[u32], option: &str) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--json", "--mode", "reliable", "--raw-image", "--target",
        "ARM:LE:32:v7:default", "--base", "0x10000", "--entry", "0x10000", "--isa", "thumb", "--option",
        "naturalops", option, "--assert", "volatile 0x40020000+0x100", "--assert", "readonly 0x10000+0x100",
        "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    let output: Value = serde_json::from_str(&stdout).unwrap();
    output["functions"][0]["code"].as_str().unwrap().to_owned()
}

#[test]
fn constants_go_right_and_negative_products_are_subtracted() {
    // int f(int a, int b) { if (a >= 48) return a - b * 8; if (a < 0) return 7; return a; }
    let words = [0xdc03282f, 0xbfb82800, 0x47702007, 0x00c1eba0, 0xbf004770];
    let on = thumb(&words, "on");
    assert!(on.contains("a0 - a1 * 8") && !on.contains("<= a0") && !on.contains("<= -1"), "{on}");
    assert!(on.contains("a0 < 0") || on.contains("a0 >= 0"), "{on}");
    let off = thumb(&words, "off");
    assert!(off.contains("a0 + a1 * -8"), "{off}");
}

#[test]
fn a_byte_reversal_is_a_call_and_a_field_shifts_first() {
    // rev r0,r0; bx lr
    let swap = [0x4770ba00];
    assert!(thumb(&swap, "on").contains("__builtin_bswap32(a0)"), "{}", thumb(&swap, "on"));
    assert!(!thumb(&swap, "off").contains("bswap"));
    // ubfx r0,r0,#4,#3; bx lr
    let field = [0x1002f3c0, 0xbf004770];
    assert!(thumb(&field, "on").contains("return a0 >> 4 & 7;"), "{}", thumb(&field, "on"));
    assert!(thumb(&field, "off").contains("(a0 & 0x7f) >> 4"), "{}", thumb(&field, "off"));
}

#[test]
fn the_pieces_of_an_unaligned_register_join_and_others_do_not() {
    // r2 = 0x40020002: v = ldrh | ldrh << 16; v |= 4; ldrh, strh, ldrh, strh.
    // r2 = 0x40020008: ldrb [0], ldrb [1], strb [1], strb [0], an aligned address.
    let words = [
        0x88134a09, 0x88108851, 0x4301ea43, 0x0304f043, 0x0c1bb299, 0x88518011, 0x4a048053, 0x78517813, 0x70117053,
        0x47702000, 0x40020002, 0x40020008,
    ];
    let on = thumb(&words, "on");
    assert!(on.contains("dat_40020002 |= 4;") && !on.contains("dat_40020004"), "{on}");
    assert!(on.contains("joined the byte or halfword accesses"), "{on}");
    assert!(on.contains("dat_40020009 = dat_40020008") || on.matches("dat_40020009").count() >= 2, "{on}");
    let off = thumb(&words, "off");
    assert!(off.contains("dat_40020004") && !off.contains("joined"), "{off}");
}

#[test]
fn an_access_scaled_by_its_width_is_an_element() {
    // ldr.w r0,[r0,r1,lsl #2]; bx lr
    let words = [0x0021f850, 0xbf004770];
    let on = thumb(&words, "on");
    assert!(on.contains("return ((unsigned int *)a0)[a1];"), "{on}");
    let off = thumb(&words, "off");
    assert!(off.contains("*(unsigned int *)(a0 + a1 * 4)"), "{off}");
}
