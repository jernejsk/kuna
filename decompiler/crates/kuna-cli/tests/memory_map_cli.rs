//! `--memory-map`: a headerless image laid out by a map file loads like the
//! linked image it came from.

use std::path::Path;

use object::{Object, ObjectSection};
use serde_json::Value;

use crate::common;

fn kuna(args: &[&str]) -> (String, String, i32) {
    let specs = common::repo_root().join("specs");
    let mut all = args.to_vec();
    all.extend(["--sleighpath", specs.to_str().unwrap()]);
    common::run_kuna(&all)
}

fn json(args: &[&str]) -> Value {
    let (stdout, stderr, status) = kuna(args);
    assert_eq!(status, 0, "{args:?}: {stderr}");
    let mut doc: Value = serde_json::from_str(&stdout).expect("JSON document");
    // The input's path, which is the only thing the two loads are told differently.
    doc.as_object_mut().unwrap().remove("binary");
    doc
}

/// Each section of the stripped ELF `poolref_arm_le32` as its own file, mapped
/// with the section's permissions at its address. Returns the map and `.text`.
fn split_poolref(dir: &Path) -> (String, String) {
    let bytes = std::fs::read(common::fixture("poolref_arm_le32")).unwrap();
    let elf = object::File::parse(&*bytes).unwrap();
    let mut map = String::from("target ARM:LE:32:v7:default\nisa arm\n");
    for (name, perms) in [(".text", "r-x"), (".rodata", "r--"), (".data", "rw-")] {
        let section = elf.section_by_name(name).unwrap();
        let file = format!("{}.bin", &name[1..]);
        std::fs::write(dir.join(&file), section.data().unwrap()).unwrap();
        map += &format!("region 0x{:x} {perms} file={file}\n", section.address());
    }
    map += &format!("entry 0x{:x}\n", elf.entry());
    let path = dir.join("poolref.map");
    std::fs::write(&path, map).unwrap();
    let text = dir.join("text.bin");
    (path.to_str().unwrap().to_owned(), text.to_str().unwrap().to_owned())
}

fn without_sizes(mut doc: Value) -> Value {
    for function in doc["functions"].as_array_mut().unwrap() {
        function.as_object_mut().unwrap().remove("size");
    }
    doc
}

#[test]
fn a_map_of_the_sections_matches_the_linked_image() {
    let dir = tempfile::tempdir().unwrap();
    let (map, text) = split_poolref(dir.path());
    let elf = common::fixture("poolref_arm_le32");
    let raw = ["--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "arm", "--entry", "0x10000"];
    for command in ["functions", "decompile-all"] {
        let from_map = json(&[command, &map, "--memory-map", "--json"]);
        let from_elf = json(&[command, &elf, "--isa", "arm", "--json"]);
        assert_eq!(without_sizes(from_map.clone()), without_sizes(from_elf), "{command}");
        assert_eq!(from_map["count"], 5, "{from_map}");
        // Extents follow the headerless rule, as for the same code as a raw image.
        let mut args = vec![command, text.as_str(), "--json"];
        args.extend(raw);
        let from_raw = json(&args);
        let sizes = |doc: &Value| -> Vec<Value> { doc["functions"].as_array().unwrap().iter().map(|f| f["size"].clone()).collect() };
        assert_eq!(sizes(&from_map), sizes(&from_raw), "{command}");
    }
    // The pool word at 0x10028 is in read-only code, so it folds to the string
    // it points at; as a raw image, whose bytes may be written, it does not.
    let code = |doc: Value| doc["functions"][0]["code"].as_str().unwrap().to_owned();
    let from_map = code(json(&["decompile-all", &map, "--memory-map", "--json", "--addr", "0x10020"]));
    assert!(from_map.contains("return \"kuna poolref prompt\";"), "{from_map}");
    let mut args = vec!["decompile-all", text.as_str(), "--json", "--addr", "0x10020"];
    args.extend(raw);
    let from_raw = code(json(&args));
    assert!(from_raw.contains("return dat_10028;"), "{from_raw}");
}

/// 40 bytes of Thumb code at 0 that index a word table copied to RAM at
/// 0x20000000, reading the index from zero-filled RAM at 0x20000014.
fn two_regions(dir: &Path, extra: &str) -> String {
    let flash: [u8; 40] = [
        0x03, 0x4b, 0x04, 0x4a, 0x19, 0x68, 0x01, 0x23, 0x0b, 0x40, 0x9b, 0x00, 0x98, 0x58, 0x70, 0x47,
        0x14, 0x00, 0x00, 0x20, 0x0c, 0x00, 0x00, 0x20, 0x00, 0xb5, 0x83, 0xb0, 0xff, 0xf7, 0xf0, 0xff,
        0x01, 0x90, 0x01, 0x9b, 0xfe, 0xe7, 0xc0, 0x46,
    ];
    let ram: [u8; 20] = [
        0x6f, 0x6b, 0, 0, 0x66, 0x61, 0x69, 0x6c, 0, 0, 0, 0, 0, 0, 0, 0x20, 0x04, 0, 0, 0x20,
    ];
    std::fs::write(dir.join("flash.bin"), flash).unwrap();
    std::fs::write(dir.join("ram.bin"), ram).unwrap();
    let path = dir.join("two.map");
    std::fs::write(
        &path,
        format!(
            "target ARM:LE:32:v5t:default\n\
             isa thumb\n\
             region 0x0        r-x file=flash.bin\n\
             region 0x20000000 rw- file=ram.bin\n\
             region 0x20000014 rw- size=0x4      # zero-filled\n\
             {extra}"
        ),
    )
    .unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn zero_filled_ram_is_read_and_a_pool_into_flash_folds() {
    let dir = tempfile::tempdir().unwrap();
    let map = two_regions(dir.path(), "entry 0x19=start\n");
    let doc = json(&["decompile-all", &map, "--memory-map", "--json"]);
    let names: Vec<(u64, &str)> = doc["functions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["address"].as_u64().unwrap(), f["name"].as_str().unwrap()))
        .collect();
    assert_eq!(names, [(0x0, "sub_0"), (0x18, "start")]);
    let code = doc["functions"][0]["code"].as_str().unwrap();
    assert!(code.contains("(dat_20000014 & 1) * 4 + 0x2000000c"), "{code}");

    // `--addr` both seeds and selects, as on a raw image.
    let map = two_regions(dir.path(), "");
    let doc = json(&["decompile-all", &map, "--memory-map", "--json", "--addr", "0x0"]);
    assert_eq!(doc["count"], 1, "{doc}");
}

#[test]
fn a_prologue_after_a_return_is_a_function_start() {
    let dir = tempfile::tempdir().unwrap();
    // movs r0,#0x11; bx lr | push {r4,lr}; sub sp,#8; movs r0,#0x33; add sp,#8; pop {r4,pc}
    let code = [0x11, 0x20, 0x70, 0x47, 0x10, 0xb5, 0x82, 0xb0, 0x33, 0x20, 0x02, 0xb0, 0x10, 0xbd];
    std::fs::write(dir.path().join("flash.bin"), code).unwrap();
    let map = dir.path().join("m.map");
    std::fs::write(&map, "target ARM:LE:32:v7:default\nisa thumb\nregion 0x0 r-x file=flash.bin\nentry 0x1\n").unwrap();
    let map = map.to_str().unwrap();
    let starts = |extra: &[&str]| -> Vec<u64> {
        let mut args = vec!["functions", map, "--memory-map", "--json"];
        args.extend(extra);
        json(&args)["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect()
    };
    assert_eq!(starts(&[]), [0x0, 0x4]);
    assert_eq!(starts(&["--option", "funcstart_patterns", "off"]), [0x0]);
}

#[test]
fn a_cortex_m_vector_table_names_its_handlers() {
    let dir = tempfile::tempdir().unwrap();
    let mut flash = Vec::new();
    for word in [0x2000_1000u32, 0x0800_000d, 0x0800_0011] {
        flash.extend(word.to_le_bytes());
    }
    flash.extend([0x11, 0x20, 0x70, 0x47, 0x22, 0x20, 0x70, 0x47]); // movs r0,#N; bx lr
    std::fs::write(dir.path().join("flash.bin"), flash).unwrap();
    let map = dir.path().join("m.map");
    std::fs::write(
        &map,
        "target ARM:LE:32:Cortex:default\n\
         region 0x08000000 r-x file=flash.bin\n\
         region 0x20000000 rw- size=0x1000\n\
         vectors cortex-m 0x08000000\n",
    )
    .unwrap();
    let map = map.to_str().unwrap();
    let doc = json(&["decompile-all", map, "--memory-map", "--json", "--functions", "NMI_Handler"]);
    assert_eq!(doc["functions"][0]["address"], 0x0800_0010, "{doc}");
    assert!(doc["functions"][0]["code"].as_str().unwrap().contains("return 0x22;"), "{doc}");
    let doc = json(&["functions", map, "--memory-map", "--json"]);
    let names: Vec<&str> = doc["functions"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Reset_Handler", "NMI_Handler"]);
}

#[test]
fn mistakes_are_named_and_other_commands_refuse_the_flag() {
    let dir = tempfile::tempdir().unwrap();
    let in_dir = |name: &str, extra: &str| {
        let sub = dir.path().join(name);
        std::fs::create_dir(&sub).unwrap();
        two_regions(&sub, extra)
    };
    let overlap = in_dir("overlap", "entry 0x0\nregion 0x20000010 rw- size=0x10\n");
    let outside = in_dir("outside", "entry 0x30000000\n");
    let missing = in_dir("missing", "entry 0x0\nregion 0x10000000 r-- file=rom.bin\n");
    let good = in_dir("good", "entry 0x0\n");
    let cases: &[(&[&str], &str)] = &[
        (&["functions", &overlap, "--memory-map"], "two.map:7: region 0x20000010 overlaps region 0x20000000 on line 4"),
        (&["functions", &outside, "--memory-map"], "two.map:6: entry 0x30000000 is outside every executable region"),
        (&["functions", &missing, "--memory-map"], "two.map:7: cannot read rom.bin (resolved to "),
        (&["functions", &good, "--memory-map", "--base", "0"], "--base does not apply to --memory-map input"),
        (&["functions", &good, "--memory-map", "--raw-image"], "two ways to load a headerless image"),
        (&["functions", &good, "--memory-map", "--isa", "arm", "--entry", "0x19"],
         "--entry/--addr 0x19 is a Thumb address (bit 0 set), but this map decodes as arm"),
        (&["decompile-all", &good, "--memory-map", "--jobs", "2"], "--jobs does not apply to --memory-map"),
        (&["decompile-graph", &good, "--memory-map"], "--memory-map is not supported by decompile-graph yet"),
        (&["decompile", &good, "0x0", "--memory-map"], "--memory-map is not supported by decompile yet"),
        (&["disassemble", &good, "0x0", "--memory-map"], "--memory-map is not supported by disassemble yet"),
        (&["xrefs", &good, "--memory-map", "--to", "0x0"], "--memory-map is not supported by xrefs yet"),
        (&["strings", &good, "--memory-map"], "--memory-map is not supported by strings yet"),
    ];
    for (args, expected) in cases {
        let (_stdout, stderr, status) = kuna(args);
        assert_ne!(status, 0, "{args:?} unexpectedly succeeded");
        assert!(stderr.contains(expected), "{args:?}: expected {expected:?}, got {stderr:?}");
    }
}
