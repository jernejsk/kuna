//! An unread parameter whose register the caller never mentions.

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
fn a_register_the_caller_never_mentions() {
    // #define N __attribute__((noinline))
    // unsigned ext2(unsigned, unsigned);
    // N unsigned g(unsigned long unread, unsigned b) { ext2(65536, b); return __builtin_bswap32(b); }
    // N int f(unsigned long a, unsigned b, int c) { g((unsigned)-c, b); return (c >> 3) + b; }
    let bytes = [
        0x53, 0x89, 0xf3, 0xbf, 0x00, 0x00, 0x01, 0x00, 0xe8, 0xf3, 0x1f, 0x00, 0x00, 0x0f, 0xcb, 0x89, 0xd8,
        0x5b, 0xc3, 0x66, 0x66, 0x66, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x55, 0x53,
        0x50, 0x89, 0xd3, 0x89, 0xf5, 0xe8, 0xd4, 0xff, 0xff, 0xff, 0xc1, 0xfb, 0x03, 0x01, 0xeb, 0x89, 0xd8,
        0x48, 0x83, 0xc4, 0x08, 0x5b, 0x5d, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10020",
    ]);
    let code = body(&output, 0x10020);
    assert!(code.contains("sub_10000(0,a1)"), "{code}");
}
