//! A Keil runtime helper works on a `long` in R4-R7 a byte at a time.

use crate::common;

/// shl (0x40) shifts R4:R5:R6:R7 left by R0; its caller (0x0) shifts the long
/// at 0x30 by 3 and stores it at 0x34.
///
/// 0x00 MOV R4,30 / R5,31 / R6,32 / R7,33; MOV R0,#3; LCALL 0x40;
///      MOV 34,R4 / 35,R5 / 36,R6 / 37,R7; RET
/// 0x40 INC R0; SJMP 0x50; 0x43 CLR C; then for R7, R6, R5, R4: MOV A,Rn;
///      RLC A; MOV Rn,A; 0x50 DJNZ R0,0x43; RET
const CALLER: [u8; 22] = [
    0xac, 0x30, 0xad, 0x31, 0xae, 0x32, 0xaf, 0x33, 0x78, 0x03, 0x12, 0x00, 0x40, 0x8c, 0x34, 0x8d, 0x35, 0x8e, 0x36,
    0x8f, 0x37, 0x22,
];
const SHL: [u8; 19] = [
    0x08, 0x80, 0x0d, 0xc3, 0xef, 0x33, 0xff, 0xee, 0x33, 0xfe, 0xed, 0x33, 0xfd, 0xec, 0x33, 0xfc, 0xd8, 0xf1, 0x22,
];

/// Decompile `parts`, each placed at its offset, as a raw Keil image.
fn decompile(parts: &[(usize, &[u8])]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("image.bin");
    let mut bytes = [0u8; 0x70];
    for (at, code) in parts {
        bytes[*at..at + code.len()].copy_from_slice(code);
    }
    std::fs::write(&image, bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let (out, err, status) = common::run_kuna(&[
        "decompile-all", image.to_str().unwrap(), "--raw-image", "--target", "8051:BE:16:default:keil", "--base", "0x0",
        "--entry", "0x0", "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{out}\n{err}");
    out
}

#[test]
fn a_long_shift_takes_its_count_and_returns_the_long() {
    let out = decompile(&[(0, &CALLER), (0x40, &SHL)]);
    // The count arrives in R0, which no compiled function takes an argument in.
    assert!(out.contains("CONCAT11(dat_30,dat_31),3);"), "{out}");
    let shl = &out[out.find("// Function: sub_40 ").expect("the helper is listed")..];
    assert!(shl.contains("unsigned int sub_40(unsigned short a0,unsigned short a1,char a2)"), "{out}");
    assert!(shl.contains("  return v"), "{out}");
}

/// 0x00 MOV R0,#0x35; MOV @R0,#1; LCALL 0x40; LCALL 0x50; RET
/// 0x40 MOV R0,31; MOV 32,R0; RET
/// 0x50 MOV 30,R0; RET
#[test]
fn a_register_an_earlier_call_clobbered_is_no_argument() {
    let out = decompile(&[
        (0, &[0x78, 0x35, 0x76, 0x01, 0x12, 0x00, 0x40, 0x12, 0x00, 0x50, 0x22]),
        (0x40, &[0xa8, 0x31, 0x88, 0x32, 0x22]),
        (0x50, &[0x88, 0x30, 0x22]),
    ]);
    assert!(out.contains("  sub_50();"), "{out}");
}
