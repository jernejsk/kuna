//! A switch recovered from compares enters a case through a block that other code shares.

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
fn a_shared_move_in_front_of_the_return_stays() {
    // __attribute__((naked)) unsigned g(unsigned p,unsigned a,unsigned s){__asm__("and.w r2,r2,#7\n cmp r2,#2\n beq 1f\n cmp r2,#4\n beq 2f\n cmp r2,#1\n beq 4f\n"
    //  "3: movs r2,#1\n 5: cmp r1,#7\n bls 4f\n mov r0,r1\n 6: bx lr\n 1: adds r1,r0,#5\n b 3b\n 2: movs r3,#0\n mvn.w r2,r1,ror #9\n strb r3,[r0,#12]\n b 5b\n 4: mov r0,r2\n b 6b");}
    let bytes = [
        0x02, 0xf0, 0x07, 0x02, 0x02, 0x2a, 0x08, 0xd0, 0x04, 0x2a, 0x08, 0xd0, 0x01, 0x2a, 0x0b, 0xd0, 0x01,
        0x22, 0x07, 0x29, 0x08, 0xd9, 0x08, 0x46, 0x70, 0x47, 0x41, 0x1d, 0xf8, 0xe7, 0x00, 0x23, 0x6f, 0xea,
        0x71, 0x22, 0x03, 0x73, 0xf4, 0xe7, 0x10, 0x46, 0xf5, 0xe7,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "thumb",
        "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("case 1:"), "{code}");
    assert!(code.contains("v1 = a2 & 7;"), "{code}");
    assert!(code.contains("a1 = v1;"), "{code}");
}
