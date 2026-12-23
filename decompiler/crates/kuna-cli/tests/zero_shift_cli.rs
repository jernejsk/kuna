//! Zero shifted by an unknown count is zero.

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
fn the_upper_half_of_a_dividend() {
    // __attribute__((naked)) unsigned long f(unsigned x,unsigned y){__asm__("mov %esi,%ecx\n mov %edi,%eax\n xor %edx,%edx\n shl %cl,%edx\n mov $1000,%ecx\n div %rcx\n ret");}
    let bytes = [
        0x89, 0xf1, 0x89, 0xf8, 0x31, 0xd2, 0xd3, 0xe2, 0xb9, 0xe8, 0x03, 0x00, 0x00, 0x48, 0xf7, 0xf1, 0xc3,
        0x0f, 0x0b,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("/ 1000"), "{code}");
    assert!(!code.contains("0 <<"), "{code}");
    assert!(!code.contains("_0_12_"), "{code}");
}
