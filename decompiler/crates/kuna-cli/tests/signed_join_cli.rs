//! Two joined bytes compared as a signed number need a cast.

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
fn two_bytes_compared_signed() {
    // __attribute__((naked)) int f(unsigned x,unsigned s,unsigned short*p){__asm__("fmov s0,w0\n cbz w1,1f\n cnt v0.8b,v0.8b\n addv b0,v0.8b\n 1: smov w1,v0.h[0]\n ror w0,w0,#24\n cmp w1,#3\n csel w0,w0,wzr,lt\n strh w0,[x2]\n ret");}
    let bytes = [
        0x00, 0x00, 0x27, 0x1e, 0x61, 0x00, 0x00, 0x34, 0x00, 0x58, 0x20, 0x0e, 0x00, 0xb8, 0x31, 0x0e, 0x01,
        0x2c, 0x02, 0x0e, 0x00, 0x60, 0x80, 0x13, 0x3f, 0x0c, 0x00, 0x71, 0x00, 0xb0, 0x9f, 0x1a, 0x40, 0x00,
        0x00, 0x79, 0xc0, 0x03, 0x5f, 0xd6, 0xc0, 0x03, 0x5f, 0xd6,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "AARCH64:LE:64:v8A", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("(short)CONCAT11("), "{code}");
}
