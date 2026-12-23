//! Thumb's `push {r3, lr}` aligns the stack and takes no argument in r3.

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
fn an_unread_parameter_in_front_of_the_last() {
    // unsigned ext2(unsigned,unsigned);
    // __attribute__((naked)) int k(char*p,int a,int b){__asm__("push {r3,lr}\n ldrb r1,[r0,#19]\n mov r0,r2\n bl ext2\n movs r0,#0\n pop {r3,pc}");}
    // __attribute__((naked)) int f(short*p,int x){__asm__("ldrh r3,[r0,#8]\n mov r2,r1\n push {r4,r5,lr}\n mov r5,r0\n eor.w r4,r3,r1\n sub sp,#12\n orrs r1,r3\n and.w r3,r4,#7\n cbnz r3,1f\n strd r1,r2,[sp]\n bl k\n ldrd r1,r2,[sp]\n 1: subs r0,r4,r1\n strh r0,[r5,#8]\n mov r0,r2\n add sp,#12\n pop {r4,r5,pc}");}
    let bytes = [
        0x08, 0xb5, 0xc1, 0x7c, 0x10, 0x46, 0x01, 0xf0, 0xfb, 0xff, 0x00, 0x20, 0x08, 0xbd, 0x00, 0xbf, 0x03,
        0x89, 0x0a, 0x46, 0x30, 0xb5, 0x05, 0x46, 0x83, 0xea, 0x01, 0x04, 0x83, 0xb0, 0x19, 0x43, 0x04, 0xf0,
        0x07, 0x03, 0x2b, 0xb9, 0xcd, 0xe9, 0x00, 0x12, 0xff, 0xf7, 0xe9, 0xff, 0xdd, 0xe9, 0x00, 0x12, 0x60,
        0x1a, 0x28, 0x81, 0x10, 0x46, 0x03, 0xb0, 0x30, 0xbd,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "thumb",
        "--entry", "0x10000", "--entry", "0x10010", "--assert",
        "prototype 0x12000 unsigned int ext2(unsigned int x,unsigned int y)",
    ]);
    let code = body(&output, 0x10010);
    assert!(code.contains("sub_10000(a0,v1,a1"), "{code}");
    assert!(!code.contains("sub_10000(a0,a1,"), "{code}");
}
