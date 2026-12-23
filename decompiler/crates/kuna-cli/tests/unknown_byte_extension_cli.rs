//! The zero extension of a computed byte of no known type.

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
fn a_masked_field_is_unsigned() {
    // typedef unsigned u32; typedef int i32; typedef unsigned long long u64; typedef long long i64; typedef unsigned short u16; typedef short i16; typedef unsigned char u8; typedef signed char i8;
    // typedef struct { u32 a; i32 b; u16 c; i16 d; u8 e; i8 f; u8 g[2]; } S;
    // u32 ext2(u32, u32);
    // u32 f(S *p, i32 x1, i16 x2)
    // {
    //   x1 += -(24 | p->e);
    //   switch (x2 & 3) {
    //   case 0: p->b = 0; p->e = x2 - x1; break;
    //   case 2: p->f = 0;
    //   case 1: ext2(x1, p->a); break;
    //   default: p->e = 0;
    //   }
    //   return x2;
    // }
    let bytes = [
        0x53, 0x0f, 0xb6, 0x47, 0x0c, 0x48, 0x89, 0xf9, 0x89, 0xd3, 0x83, 0xc8, 0x18, 0x0f, 0xb6, 0xc0, 0x29,
        0xc6, 0x89, 0xd0, 0x83, 0xe0, 0x03, 0x89, 0xf7, 0x66, 0x83, 0xf8, 0x01, 0x74, 0x25, 0x66, 0x83, 0xf8,
        0x02, 0x74, 0x1b, 0x66, 0x85, 0xc0, 0x75, 0x26, 0x89, 0xd0, 0xc7, 0x41, 0x04, 0x00, 0x00, 0x00, 0x00,
        0x29, 0xf0, 0x88, 0x41, 0x0c, 0x0f, 0xbf, 0xc3, 0x5b, 0xc3, 0x0f, 0x1f, 0x00, 0xc6, 0x41, 0x0d, 0x00,
        0x8b, 0x31, 0xe8, 0xb5, 0x1f, 0x00, 0x00, 0x0f, 0xbf, 0xc3, 0x5b, 0xc3, 0x0f, 0xbf, 0xc3, 0xc6, 0x41,
        0x0c, 0x00, 0x5b, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("(unsigned char)("), "{code}");
    assert!(!code.contains("(unsigned int)(a0->field_0xc | 0x18)"), "{code}");
}
