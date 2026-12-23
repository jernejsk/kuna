//! An AArch64 instruction with a 32-bit result writes all of the register.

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
fn a_pointer_beside_fmov_stays_whole() {
    // #define N __attribute__((noinline))
    // typedef struct { int a; char pad[8]; char e; } S;
    // N int f(S *p, signed char x);
    // N int g(S *p, short x);
    // int f(S *p, signed char x) { g(p, x); return __builtin_popcount(x); }
    // N int g(S *p, short x) { p->e = x; return x; }
    let bytes = [
        0xfd, 0x7b, 0xbe, 0xa9, 0xfd, 0x03, 0x00, 0x91, 0xf3, 0x0b, 0x00, 0xf9, 0x33, 0x1c, 0x00, 0x13, 0xe1,
        0x03, 0x13, 0x2a, 0x08, 0x00, 0x00, 0x94, 0x60, 0x02, 0x27, 0x1e, 0xf3, 0x0b, 0x40, 0xf9, 0x00, 0x58,
        0x20, 0x0e, 0xfd, 0x7b, 0xc2, 0xa8, 0x00, 0xb8, 0x31, 0x0e, 0x00, 0x00, 0x26, 0x1e, 0xc0, 0x03, 0x5f,
        0xd6, 0xe2, 0x03, 0x00, 0xaa, 0x20, 0x3c, 0x00, 0x13, 0x40, 0x30, 0x00, 0x39, 0xc0, 0x03, 0x5f, 0xd6,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "AARCH64:LE:64:v8A", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("(void *a0"), "{code}");
    assert!(!code.contains("unsigned int a0"), "{code}");
}
