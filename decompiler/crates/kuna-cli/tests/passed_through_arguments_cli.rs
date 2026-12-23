//! Three arguments that a function only passes on do not hide the fourth it computes.

use crate::common;

#[test]
fn a_computed_argument_behind_three_untouched_ones_is_passed() {
    // f(a, b, p): p[3] = four(a, b, p, a + 7);   nothing sets r0, r1 and r2
    // four(a, b, p, y): return a + *p * y;
    let words = [
        0x4614b510, 0xf0001dc3, 0x60e0f80b, 0xbf00bd10, 0x4614b510, 0xf8d41dc3, 0x47e0c000, 0xbd1060e0,
        0xfb026812, 0x47700003,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    assert!(stdout.contains("(a0,a1,a2,a0 + 7);"), "{stdout}");
}

fn decompile(words: &[u32], target: &str, extra: &[&str]) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec!["decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", target, "--base", "0x8000"];
    args.extend(["--entry", "0x8000", "--sleighpath", specs.to_str().unwrap()]);
    args.extend(extra);
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

#[test]
fn an_unread_argument_holds_the_place_of_the_next() {
    // f(p, x): v = clz(p[1] | 1); return g(v, x) + (x << v);    g(a, x): return x * x + 3;
    let words = [
        0xe92d4010, 0xe5904004, 0xe24dd008, 0xe3844001, 0xe16f4f14, 0xe1a00004, 0xe58d1004, 0xeb000003,
        0xe59d1004, 0xe0800411, 0xe28dd008, 0xe8bd8010, 0xe0010191, 0xe2810003, 0xe12fff1e,
    ];
    let stdout = decompile(&words, "ARM:LE:32:v7:default", &["--isa", "arm"]);
    assert!(stdout.contains("(v1,a1)"), "{stdout}");
}

#[test]
fn a_call_with_a_stated_list_is_not_variadic() {
    // f(p, x): v = clz(p[1] | 1); g(v, x); return x << v;    g(a, x): e(0xe10, e(0xe10, x) % 25); return 0;
    let words = [
        0xa9be7bfd, 0x910003fd, 0xa90153f3, 0x2a0103f4, 0xb9400413, 0x32000273, 0x5ac01273, 0x2a1303e0,
        0x94000005, 0x1ad32280, 0xa94153f3, 0xa8c27bfd, 0xd65f03c0, 0xa9bf7bfd, 0x5281c200, 0x910003fd,
        0x940003f0, 0x2a0003e1, 0x5290a3e2, 0x52800323, 0x72aa3d62, 0x5281c200, 0x9ba27c22, 0xd363fc42,
        0x1b038441, 0x940003e7, 0x52800000, 0xa8c17bfd, 0xd65f03c0,
    ];
    let prototype = "prototype 0x9000 unsigned int e(unsigned int a,unsigned int b)";
    let stdout = decompile(&words, "AARCH64:LE:64:v8A", &["--define-function", "0x9000=e", "--assert", prototype]);
    assert!(stdout.contains("(v1,a1);"), "{stdout}");
}
