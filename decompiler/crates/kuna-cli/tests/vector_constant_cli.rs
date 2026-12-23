//! A constant equal to the address of a vector that the image does not hold is a number.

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
fn a_constant_next_to_the_high_vectors() {
    // int f(int a,int b){ return b-0xfff8; }
    let bytes = [
        0xff, 0x0c, 0x41, 0xe2, 0xf8, 0x00, 0x40, 0xe2, 0x1e, 0xff, 0x2f, 0xe1,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "arm", "--entry",
        "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("a1 - 0xfff8"), "{code}");
    assert!(!code.contains("SupervisorCall"), "{code}");
}
