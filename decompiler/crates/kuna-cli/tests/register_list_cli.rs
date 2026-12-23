//! Device registers named from a plain list of blocks (`--svd` with a text file).

use crate::common;

const LIST: &str = "\
# name, address and size, then the registers it is known to hold
PHY 0x40020000+0x100
    0x4 CTRL
    0x20 LANE[4] 8
COM 0x40021000+0x100
";

fn decompile(list: &str) -> (String, String, i32) {
    // f(x): r3 = 0x40020000; r3[0x4] = x; r3[0x90] = 1; (char)r3[0x22] = 1; r3 = 0x40021000; return r3[0x8];
    let words: [u32; 7] = [0x22014b04, 0xf8c36058, 0xf8832090, 0x4b022022, 0x47706898, 0x40020000, 0x40021000];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let registers = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(registers.path(), list).unwrap();
    let specs = common::repo_root().join("specs");
    common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--assert", "readonly 0x8000+0x1c", "--svd",
        registers.path().to_str().unwrap(), "--sleighpath", specs.to_str().unwrap(),
    ])
}

#[test]
fn a_register_has_its_name_or_its_block_and_offset() {
    let (stdout, stderr, status) = decompile(LIST);
    assert_eq!(status, 0, "{stderr}");
    for line in ["PHY_CTRL = a0;", "PHY_90 = 1;", "PHY_LANE[2] = 1;", "return COM_8;"] {
        assert!(stdout.contains(line), "{line}: {stdout}");
    }
}

#[test]
fn a_mistake_names_its_line() {
    for (list, message) in [
        ("PHY 0x40020000\n", "line 1: a block is <name> <hex address>+<hex size>"),
        ("  0x4 CTRL\n", "line 1: a register comes before the first block"),
        ("PHY 0x40020000+0x100\n  0x100 LAST\n", "line 2: LAST ends outside PHY"),
        ("PHY 0x40020000+0x100\n  0x4 A\n  0x8 A\n", "line 3: PHY_A is named twice"),
        ("PHY 0x40020000+0x100\n  0x4 A 12\n", "line 2: a register is <hex offset> <name>"),
    ] {
        let (_, stderr, status) = decompile(list);
        assert!(status != 0 && stderr.contains(message), "{message}: {stderr}");
    }
}
