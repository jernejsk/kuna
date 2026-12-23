//! A call result moved to the register of an argument is that argument.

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
fn behind_an_unread_parameter() {
    // unsigned ext1(unsigned), ext2(unsigned,unsigned);
    // __attribute__((naked)) int k(int a,int b){__asm__("mov.w r0,r1,ror #22\n push {r3,lr}\n bl ext1\n movs r0,#180\n pop {r3,pc}");}
    // __attribute__((naked)) int f(int*p,int a,int b){__asm__("push {r4,r5,r6,lr}\n mov r6,r0\n mov r5,r1\n movw r0,#65535\n mov r1,r2\n mov r4,r2\n bl ext2\n mov r1,r0\n cmp r5,#0\n blt 1f\n ands r3,r4,r1\n str r3,[r6,#4]\n sxtb r0,r1\n bl k\n 1: movs r0,#1\n pop {r4,r5,r6,pc}");}
    let bytes = [
        0x4f, 0xea, 0xb1, 0x50, 0x08, 0xb5, 0x01, 0xf0, 0xfb, 0xff, 0xb4, 0x20, 0x08, 0xbd, 0x00, 0xbf, 0x70,
        0xb5, 0x06, 0x46, 0x0d, 0x46, 0x4f, 0xf6, 0xff, 0x70, 0x11, 0x46, 0x14, 0x46, 0x01, 0xf0, 0xf7, 0xff,
        0x01, 0x46, 0x00, 0x2d, 0x05, 0xdb, 0x14, 0xea, 0x01, 0x03, 0x73, 0x60, 0x48, 0xb2, 0xff, 0xf7, 0xe6,
        0xff, 0x01, 0x20, 0x70, 0xbd,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "thumb",
        "--entry", "0x10000", "--entry", "0x10010",
    ]);
    let code = body(&output, 0x10010);
    assert!(code.contains(",v1);"), "{code}");
    assert!(!code.contains("& a"), "{code}");
}
