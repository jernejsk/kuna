//! A function may use nothing but a parameter that arrives on the stack.

use crate::common;

fn decompile(bytes: &[u8], target: &str, more: &[&str]) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec![
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", target, "--base", "0x10000",
        "--entry", "0x10000", "--sleighpath", specs.to_str().unwrap(),
    ];
    args.extend_from_slice(more);
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

#[test]
fn the_fifth_parameter_is_one_when_no_register_is_read() {
    // movs r1,#0; ldrh.w r0,[sp]; bx lr
    let code = decompile(&[0x00, 0x21, 0xbd, 0xf8, 0x00, 0x00, 0x70, 0x47], "ARM:LE:32:Cortex", &["--isa", "thumb"]);
    assert!(code.contains("a4)") && code.contains("return a4;"), "{code}");
}
