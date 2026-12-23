//! The place of a parameter that the callee never reads.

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
fn an_unset_first_register_moves_no_argument() {
    // #define N __attribute__((noinline))
    // extern int G; unsigned ext(unsigned);
    // N int g(int unused, unsigned x, unsigned y) { G = x; return x * 3 + y; }
    // N int h(int unused, unsigned x) { G = x; return x * 3; }
    // N int f(unsigned a, unsigned b) { ext(a); return g(a, b & 0xff, a); }
    // N unsigned k(unsigned a, unsigned b) { ext(b); h(3, b); return a; }
    let bytes = [
        0x89, 0x35, 0xfa, 0x1f, 0x00, 0x00, 0x8d, 0x04, 0x76, 0x01, 0xd0, 0xc3, 0x0f, 0x1f, 0x40, 0x00, 0x89,
        0x35, 0xea, 0x1f, 0x00, 0x00, 0x8d, 0x04, 0x76, 0xc3, 0x66, 0x0f, 0x1f, 0x44, 0x00, 0x00, 0x55, 0x53,
        0x50, 0x89, 0xf3, 0x89, 0xfd, 0xe8, 0xe4, 0x1f, 0x00, 0x00, 0x0f, 0xb6, 0xf3, 0x89, 0xea, 0x48, 0x83,
        0xc4, 0x08, 0x5b, 0x5d, 0xe9, 0xc4, 0xff, 0xff, 0xff, 0x0f, 0x1f, 0x40, 0x00, 0x55, 0x53, 0x50, 0x89,
        0xf3, 0x89, 0xfd, 0x89, 0xf7, 0xe8, 0xc2, 0x1f, 0x00, 0x00, 0x89, 0xde, 0xe8, 0xbb, 0xff, 0xff, 0xff,
        0x89, 0xe8, 0x48, 0x83, 0xc4, 0x08, 0x5b, 0x5d, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10010", "--entry", "0x10020", "--entry", "0x10040",
    ]);
    let code = body(&output, 0x10020);
    assert!(code.contains("sub_10000(0,"), "{code}");
    let code = body(&output, 0x10040);
    assert!(code.contains("sub_10010(0,a1)"), "{code}");
}
