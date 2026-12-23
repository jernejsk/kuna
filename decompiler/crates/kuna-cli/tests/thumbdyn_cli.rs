//! (kuna `ptrentry`, entry oracles) A stripped dynamic armhf `-mthumb` image:
//! no relocation word is a code pointer, and the Thumb-bit `.dynamic` entries
//! and `main` decode as Thumb.

use serde_json::Value;

use crate::common;

/// thumbdyn_armhf.c: main 0x410 (bl twice), deregister_tm_clones 0x484,
/// register_tm_clones 0x4b0, __do_global_dtors_aux 0x4e4 (FINI_ARRAY 0x4e5,
/// bl 0x484), frame_dummy 0x524 (INIT_ARRAY 0x525, b 0x4b0), twice 0x528.
/// `.rel.dyn` holds R_ARM_GLOB_DAT with r_info 0x415.
fn functions(args: &[&str]) -> Vec<u64> {
    let image = common::repo_root().join("decompiler/crates/kuna-analysis/tests/fixtures/thumbdyn_armhf");
    let specs = common::repo_root().join("specs");
    let mut all = vec!["functions", image.to_str().unwrap()];
    all.extend(args);
    all.extend(["--json", "--sleighpath", specs.to_str().unwrap()]);
    let (stdout, stderr, status) = common::run_kuna(&all);
    assert_eq!(status, 0, "{all:?}: {stderr}");
    let doc: Value = serde_json::from_str(&stdout).expect("JSON document");
    doc["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect()
}

#[test]
fn a_relocation_info_word_is_not_a_code_pointer() {
    let found = functions(&[]);
    assert!(found.contains(&0x410), "main: {found:x?}");
    assert!(!found.contains(&0x414), "r_info 0x415 of .rel.dyn names no function: {found:x?}");
}

#[test]
fn thumb_bit_entries_decode_as_thumb() {
    let found = functions(&[]);
    assert!(found.contains(&0x524), "frame_dummy (INIT_ARRAY 0x525): {found:x?}");
    assert!(found.contains(&0x528), "twice, called from Thumb main and not swallowed by frame_dummy: {found:x?}");
    assert!(found.contains(&0x484), "deregister_tm_clones, called from Thumb __do_global_dtors_aux: {found:x?}");
}

#[test]
fn isa_override_still_wins() {
    let found = functions(&["--isa", "thumb"]);
    assert!(found.contains(&0x528) && found.contains(&0x524), "{found:x?}");
}
