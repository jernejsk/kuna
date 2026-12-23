//! An argument register that heritage split.

use crate::common;

fn decompile(bytes: &[u8], options: &[&str]) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec!["decompile-all", image.path().to_str().unwrap(), "--sleighpath", specs.to_str().unwrap()];
    args.extend(options);
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

fn body(output: &str, entry: u32) -> &str {
    let start = output.find(&format!(" @ {entry:#x}")).unwrap_or_else(|| panic!("{entry:#x}: {output}"));
    output[start..].split("\n}\n").next().unwrap()
}

#[test]
fn a_short_read_of_a_register_handed_on_whole() {
    // #define N __attribute__((noinline))
    // typedef unsigned u32; typedef int i32; typedef unsigned long long u64; typedef long long i64; typedef unsigned short u16; typedef short i16; typedef unsigned char u8; typedef signed char i8;
    // typedef struct { u32 a; i32 b; u16 c; i16 d; u8 e; i8 f; u8 g[6]; u32 h[4]; u32 pad; u64 q; } S;
    // N u32 g(u32 a, u32 b) { u32 v = a; if ((u16)b >= 15 && (i16)a != 255) { v = b & 1; } return (v >> 7 | v << 25) * (a / 3); }
    // N i32 f(u64 x0, S *p, i8 x2, i32 x3)
    // {
    //   u64 v = (i16)x0, w = __builtin_bswap32(x3);
    //   p->q = ((u32)v << 11) + (u32)g((u32)x0, (u32)x3);
    //   return (i16)x0 >= (i16)x2 ? (p->e % 3 == 0 ? w : x3) : w + v;
    // }
    let bytes = [
        0x89, 0xf8, 0x66, 0x83, 0xfe, 0x0e, 0x76, 0x0d, 0x83, 0xe6, 0x01, 0x66, 0x81, 0xff, 0xff, 0x00, 0x89,
        0xf0, 0x0f, 0x44, 0xc7, 0xba, 0xab, 0xaa, 0xaa, 0xaa, 0x89, 0xff, 0xc1, 0xc8, 0x07, 0x48, 0x0f, 0xaf,
        0xfa, 0x48, 0xc1, 0xef, 0x21, 0x0f, 0xaf, 0xc7, 0xc3, 0x0f, 0x1f, 0x44, 0x00, 0x00, 0x53, 0x41, 0x89,
        0xca, 0x49, 0x89, 0xf3, 0x41, 0x89, 0xd0, 0x44, 0x89, 0xd6, 0x89, 0xcb, 0x49, 0x89, 0xf9, 0x48, 0x0f,
        0xbf, 0xcf, 0x66, 0x45, 0x0f, 0xbe, 0xc0, 0x0f, 0xcb, 0xe8, 0xae, 0xff, 0xff, 0xff, 0x89, 0xc2, 0x89,
        0xc8, 0xc1, 0xe0, 0x0b, 0x01, 0xd0, 0x49, 0x89, 0x43, 0x28, 0x8d, 0x04, 0x0b, 0x66, 0x45, 0x39, 0xc1,
        0x7c, 0x11, 0xb8, 0xab, 0xff, 0xff, 0xff, 0x41, 0xf6, 0x63, 0x0c, 0x3c, 0x55, 0x89, 0xd8, 0x41, 0x0f,
        0x47, 0xc2, 0x5b, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10030",
    ]);
    let code = body(&output, 0x10030);
    assert!(code.contains("int a0,"), "{code}");
    assert!(code.contains("sub_10000(a0,a3)"), "{code}");
    assert!(!code.contains("short a0"), "{code}");
}
