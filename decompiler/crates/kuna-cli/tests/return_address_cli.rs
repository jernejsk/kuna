//! The return address passed on and returned, as `__builtin_return_address(0)` compiles.

use crate::common;

fn decompile(bytes: &[u8], target: &[&str], at: &str) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec!["decompile", image.path().to_str().unwrap(), at, "--addr", "--raw-image", "--base", "0x1000"];
    args.extend(["--sleighpath", specs.to_str().unwrap()]);
    args.extend(target);
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

#[test]
fn an_aarch64_link_register_is_an_argument_and_a_result() {
    // trace: stp x29,x30,[sp,#-16]!; mov x1,x30; mov x29,sp; bl next; ldp x29,x30,[sp],#16; ret
    // next: mul w0,w0,w1; ret
    // me: mov x0,x30; ret
    // kept: mov x5,x30; bl next; mov x30,x5; ret
    let code = [
        0xfd, 0x7b, 0xbf, 0xa9, 0xe1, 0x03, 0x1e, 0xaa, 0xfd, 0x03, 0x00, 0x91, 0x03, 0x00, 0x00, 0x94,
        0xfd, 0x7b, 0xc1, 0xa8, 0xc0, 0x03, 0x5f, 0xd6, 0x00, 0x7c, 0x01, 0x1b, 0xc0, 0x03, 0x5f, 0xd6,
        0xe0, 0x03, 0x1e, 0xaa, 0xc0, 0x03, 0x5f, 0xd6, 0xe5, 0x03, 0x1e, 0xaa, 0xfb, 0xff, 0xff, 0x97,
        0xfe, 0x03, 0x05, 0xaa, 0xc0, 0x03, 0x5f, 0xd6,
    ];
    let target = ["--target", "AARCH64:LE:64:v8A:default"];
    let trace = decompile(&code, &target, "0x1000");
    assert!(trace.contains("// x30") && trace.contains("sub_1018(a0,v1)"), "{trace}");
    let me = decompile(&code, &target, "0x1020");
    assert!(me.contains("// x30") && me.contains("return v1;"), "{me}");
    // Moved back afterwards, it was only saved.
    let kept = decompile(&code, &target, "0x1028");
    assert!(kept.contains("sub_1018(a0,a1)"), "{kept}");
}

#[test]
fn a_thumb_link_register_is_an_argument_and_a_result() {
    // trace: push {r3,lr}; mov r1,lr; bl next; pop {r3,pc}
    // next: muls r0,r1; bx lr
    // me: mov r0,lr; bx lr
    let code = [
        0x08, 0xb5, 0x71, 0x46, 0x00, 0xf0, 0x01, 0xf8, 0x08, 0xbd, 0x48, 0x43, 0x70, 0x47, 0x70, 0x46,
        0x70, 0x47,
    ];
    let target = ["--target", "ARM:LE:32:v7:default", "--isa", "thumb"];
    let trace = decompile(&code, &target, "0x1000");
    assert!(trace.contains("// lr") && trace.contains("sub_100a(a0,v1)"), "{trace}");
    let me = decompile(&code, &target, "0x100e");
    assert!(me.contains("// lr") && me.contains("return v1;"), "{me}");
}

#[test]
fn a_risc_v_link_register_is_an_argument_and_a_result() {
    // trace: addi sp,sp,-16; sw ra,12(sp); mv a1,ra; call next; lw ra,12(sp); addi sp,sp,16; ret
    // next: mul a0,a0,a1; ret
    // me: mv a0,ra; ret
    let code = [
        0x13, 0x01, 0x01, 0xff, 0x23, 0x26, 0x11, 0x00, 0x93, 0x85, 0x00, 0x00, 0x97, 0x00, 0x00, 0x00,
        0xe7, 0x80, 0x40, 0x01, 0x83, 0x20, 0xc1, 0x00, 0x13, 0x01, 0x01, 0x01, 0x67, 0x80, 0x00, 0x00,
        0x33, 0x05, 0xb5, 0x02, 0x67, 0x80, 0x00, 0x00, 0x13, 0x85, 0x00, 0x00, 0x67, 0x80, 0x00, 0x00,
    ];
    let target = ["--target", "RISCV:LE:32:RV32IMC:default"];
    let trace = decompile(&code, &target, "0x1000");
    assert!(trace.contains("// ra") && trace.contains("sub_1020(a0,v1)"), "{trace}");
    let me = decompile(&code, &target, "0x1028");
    assert!(me.contains("// ra") && me.contains("return v1;"), "{me}");
}
