//! The negative of an `unsigned int` literal is an `unsigned int` in C.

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
fn a_long_below_the_int_range() {
    // long f(int a,long b){ return a&8 ? -0xffffff01L : b/3; }
    let bytes = [
        0x83, 0xe7, 0x08, 0x75, 0x1b, 0x48, 0xb8, 0x56, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x48, 0xf7,
        0xee, 0x48, 0xc1, 0xfe, 0x3f, 0x48, 0x89, 0xd0, 0x48, 0x29, 0xf0, 0xc3, 0x0f, 0x1f, 0x00, 0x48, 0xb8,
        0xff, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("-0xffffff01L"), "{code}");
}
