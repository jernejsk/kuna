//! An argument whose callee tests its low byte is cut to that byte.

use crate::common;

#[test]
fn a_wider_argument_of_a_bool_is_truncated() {
    // f(a, b): return k(a, (short)(a << (b & 31))) + 1;
    // k(a, x): if (a & 0x10000000) return a & 4; return (unsigned char)x ? 256 : 60;
    let words: &[u32] = &[
        0xe201101f, 0xe92d4010, 0xe1a01110, 0xe6bf1071, 0xeb000001, 0xe2800001, 0xe8bd8010, 0xe3100201,
        0x1a000004, 0xe6ef1071, 0xe3510000, 0x03a0003c, 0x13a00c01, 0xe12fff1e, 0xe2000004, 0xe12fff1e,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "arm", "--entry", "0x8000", "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    assert!(stdout.contains(",bool a1)") && stdout.contains("(unsigned char)(a0 << (a1 & 0x1f))"), "{stdout}");
}
