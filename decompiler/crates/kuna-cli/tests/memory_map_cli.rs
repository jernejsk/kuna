//! `--memory-map`: a headerless image laid out by a map file loads like the
//! linked image it came from.

use std::path::Path;

use object::{Object, ObjectSection};
use serde_json::Value;

use crate::common;

#[path = "common/arm_images.rs"]
#[allow(dead_code)]
mod arm_images;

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
        let from_elf = if command == "functions" {
            json(&[command, &elf, "--isa", "arm", "--json"])
        } else {
            // A map states its volatile regions, so the image is read without the assumption.
            json(&[command, &elf, "--isa", "arm", "--json", "--option", "unmappedvolatile", "off"])
        };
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
    // it points at; a raw image, whose bytes may be written, folds it by `poolconst`.
    let code = |doc: Value| doc["functions"][0]["code"].as_str().unwrap().to_owned();
    let from_map = code(json(&["decompile-all", &map, "--memory-map", "--json", "--addr", "0x10020"]));
    assert!(from_map.contains("return \"kuna poolref prompt\";"), "{from_map}");
    let mut args = vec!["decompile-all", text.as_str(), "--json", "--addr", "0x10020"];
    args.extend(raw);
    let from_raw = code(json(&args));
    assert!(from_raw.contains("return 0x10100;"), "{from_raw}");
    args.extend(["--option", "poolconst", "off"]);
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
             region 0x0        r-x file=flash.bin name=flash\n\
             region 0x20000000 rw- file=ram.bin name=data\n\
             region 0x20000014 rw- size=0x4 name=bss  # zero-filled\n\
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
    assert!(code.contains("((unsigned int *)0x2000000c)[dat_20000014 & 1]"), "{code}");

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

/// The words at 0x8018 name the callback at 0x8004 and the string at 0x800b,
/// whose odd address reads as a Thumb pointer to the NUL before it. From there
/// the bytes decode up to a `bx lr` (`pG`).
#[test]
fn a_string_at_an_odd_address_is_no_function() {
    let dir = tempfile::tempdir().unwrap();
    let mut code = vec![0x11, 0x20, 0x70, 0x47, 0x01, 0x20, 0x70, 0x47, 0, 0, 0];
    code.extend(b"aBCpG on\0");
    code.extend([0x03, 0x20, 0x70, 0x47]);
    code.extend(0x8005u32.to_le_bytes());
    code.extend(0x800bu32.to_le_bytes());
    std::fs::write(dir.path().join("flash.bin"), code).unwrap();
    let map = dir.path().join("m.map");
    let lines = "target ARM:LE:32:v7:default\nisa thumb\nregion 0x8000 r-x file=flash.bin\nentry 0x8001\nentry 0x8015\n";
    std::fs::write(&map, lines).unwrap();
    let doc = json(&["functions", map.to_str().unwrap(), "--memory-map", "--json"]);
    let starts: Vec<u64> = doc["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect();
    assert_eq!(starts, [0x8000, 0x8004, 0x8014], "{doc}");
}

/// The words at 0x8028 name the callback at 0x8004 and, at an odd address, a
/// byte table (0x8009) that decodes as Thumb on through the text behind it to
/// the `bx lr` at 0x8026.
#[test]
fn a_byte_table_that_decodes_on_through_text_is_no_function() {
    let dir = tempfile::tempdir().unwrap();
    let mut code = vec![0x11, 0x20, 0x70, 0x47, 0x01, 0x20, 0x70, 0x47];
    code.extend([0x1a, 0x00, 0x09, 0x0e, 0x0a, 0x11, 0x02, 0x00]);
    code.extend(b"!\"!#0123456789:;<=\0");
    code.extend([0x00, 0x00]);
    assert_eq!(code.len(), 0x25);
    code.extend([0x20, 0x70, 0x47]);
    code.extend(0x8005u32.to_le_bytes());
    code.extend(0x8009u32.to_le_bytes());
    std::fs::write(dir.path().join("flash.bin"), code).unwrap();
    let map = dir.path().join("m.map");
    let lines = "target ARM:LE:32:v7:default\nisa thumb\nregion 0x8000 r-x file=flash.bin\nentry 0x8001\nentry 0x8027\n";
    std::fs::write(&map, lines).unwrap();
    let doc = json(&["functions", map.to_str().unwrap(), "--memory-map", "--json"]);
    let starts: Vec<u64> = doc["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect();
    assert_eq!(starts, [0x8000, 0x8004, 0x8026], "{doc}");
}

#[test]
fn a_frame_push_past_an_early_return_is_no_function_start() {
    let dir = tempfile::tempdir().unwrap();
    // cbnz r0,6; movs r0,#0; bx lr | 6: push {r4-r8,lr}; sub sp,#0x60; movs r0,#0x33; add sp,#0x60; pop.w {r4-r8,pc}
    let code = [
        0x08, 0xb9, 0x00, 0x20, 0x70, 0x47, 0x2d, 0xe9, 0xf0, 0x41, 0x98, 0xb0, 0x33, 0x20, 0x18, 0xb0, 0xbd, 0xe8, 0xf0, 0x81,
    ];
    std::fs::write(dir.path().join("flash.bin"), code).unwrap();
    let map = dir.path().join("m.map");
    std::fs::write(&map, "target ARM:LE:32:v7:default\nisa thumb\nregion 0x0 r-x file=flash.bin\nentry 0x1\n").unwrap();
    let map = map.to_str().unwrap();
    let doc = json(&["functions", map, "--memory-map", "--json"]);
    let starts: Vec<(u64, u64)> = doc["functions"].as_array().unwrap().iter()
        .map(|f| (f["address"].as_u64().unwrap(), f["size"].as_u64().unwrap()))
        .collect();
    assert_eq!(starts, [(0x0, 20)], "{doc}");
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
        (&["functions", &good, "--memory-map", "--isa", "arm", "--entry", "0x19:arm"],
         "two.map: --entry: entry 0x19 is a Thumb address (bit 0 set) but states arm"),
        (&["functions", &good, "--memory-map", "--entry", "0x18:big"],
         "--entry \"0x18:big\": unknown mode \"big\" (expected ADDR, ADDR:arm or ADDR:thumb)"),
        (&["decompile-all", &good, "--memory-map", "--jobs", "2"], "--jobs does not apply to --memory-map"),
        (&["decompile", &good, "--rva", "0", "--memory-map"], "a memory map declares none; pass the address with --addr"),
        (&["decompile", &good, "0x0", "--memory-map", "--raw"], "--raw is not supported with --memory-map"),
        (&["read", &good, "0x0", "--memory-map", "--slice", "arm"], "--slice does not apply to --memory-map input"),
        (&["disassemble", &good, "0x0", "--memory-map", "--raw-image"], "two ways to load a headerless image"),
        (&["xrefs", &good, "--to", "0x0", "--entry", "0x0"], "--entry requires --memory-map"),
        (&["crypto", &good, "--memory-map"], "--memory-map is not supported by crypto"),
        (&["fid", "scan", &good, "--memory-map"], "--memory-map is not supported by fid"),
    ];
    for (args, expected) in cases {
        let (_stdout, stderr, status) = kuna(args);
        assert_ne!(status, 0, "{args:?} unexpectedly succeeded");
        assert!(stderr.contains(expected), "{args:?}: expected {expected:?}, got {stderr:?}");
    }
}

fn ok(args: &[&str]) -> String {
    let (stdout, stderr, status) = kuna(args);
    assert_eq!(status, 0, "{args:?}: {stderr}");
    stdout
}

#[test]
fn one_function_decompiles_as_in_the_whole_run() {
    let dir = tempfile::tempdir().unwrap();
    let map = two_regions(dir.path(), "entry 0x0\nentry 0x19=start\n");
    let all = json(&["decompile-all", &map, "--memory-map", "--json", "--addr", "0x0"]);
    let expected = all["functions"][0]["code"].as_str().unwrap();
    assert!(expected.contains("((unsigned int *)0x2000000c)[dat_20000014 & 1]"), "{expected}");
    assert_eq!(ok(&["decompile", &map, "0x0", "--memory-map"]).trim_end(), expected.trim_end());
    let doc = json(&["decompile", &map, "start", "--memory-map", "--json"]);
    assert_eq!(doc["functions"][0]["address"], 0x18, "{doc}");
}

#[test]
fn read_names_the_region_and_file_behind_each_byte() {
    let dir = tempfile::tempdir().unwrap();
    let map = two_regions(dir.path(), "entry 0x0\n");
    let listing = ok(&["disassemble", &map, "sub_0", "--memory-map"]);
    assert!(listing.contains("ldr r3,[0x10]") && listing.contains(".word 0x20000014"), "{listing}");
    let pcode = ok(&["raw-pcode", &map, "0x0", "--count", "1", "--memory-map"]);
    assert!(pcode.contains("COPY (ram,0x10,4)"), "{pcode}");
    let doc = json(&["read", &map, "0x20000010", "--bytes", "8", "--memory-map", "--json"]);
    let cut: Vec<(&str, &str, Value, Value)> = doc["provenance"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let segment = &p["segment"];
            (p["source"].as_str().unwrap(), segment["name"].as_str().unwrap(), p["file_offset"].clone(), segment["file"].clone())
        })
        .collect();
    assert_eq!(cut, [("file", "data", 0x10.into(), "ram.bin".into()), ("zero-fill", "bss", Value::Null, Value::Null)]);
}

#[test]
fn strings_are_listed_under_their_region_names() {
    let dir = tempfile::tempdir().unwrap();
    let map = two_regions(dir.path(), "entry 0x0\n");
    let strings = ok(&["strings", &map, "--memory-map", "--min-length", "2", "--section", "data"]);
    let rows: Vec<Vec<&str>> = strings.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
    assert_eq!(rows.iter().map(|r| (r[0], r[3], r[6])).collect::<Vec<_>>(), [("0x20000000", "data", "ok"), ("0x20000004", "data", "fail")]);
}

#[test]
fn xrefs_walk_the_functions_of_a_map() {
    let dir = tempfile::tempdir().unwrap();
    let map = two_regions(dir.path(), "entry 0x0\nentry 0x19=start\n");
    let to = ok(&["xrefs", &map, "--memory-map", "--to", "0x20000014"]);
    assert!(to.contains("0x0\tdata\tsub_0\tldr r3,[0x10]"), "{to}");
    let from = json(&["xrefs", &map, "--memory-map", "--from", "start", "--json"]);
    assert_eq!(from["coverage"]["section"], "flash", "{from}");
    assert_eq!(from["data_refs_coverage"], "none", "{from}");
    let calls: Vec<&Value> = from["xrefs"].as_array().unwrap().iter().filter(|x| x["kind"] == "call").map(|x| &x["to_address"]).collect();
    assert_eq!(calls, [&Value::from(0)], "{from}");
}

#[test]
fn the_graph_of_a_map_has_its_functions() {
    let dir = tempfile::tempdir().unwrap();
    let map = two_regions(dir.path(), "entry 0x0\nentry 0x19=start\n");
    let graph: Value = serde_json::from_str(&ok(&["decompile-graph", &map, "--memory-map"])).unwrap();
    let nodes: Vec<u64> = graph["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect();
    assert_eq!(nodes, [0x0, 0x18], "{graph}");
    assert_eq!(graph["binary"]["analysisImageBase"], 0, "{graph}");
}

#[test]
fn overlays_apply_to_a_map_load() {
    let dir = tempfile::tempdir().unwrap();
    let map = two_regions(dir.path(), "entry 0x0\n");
    let header = dir.path().join("t.h");
    std::fs::write(&header, "typedef unsigned int u32;\n").unwrap();
    let (code, stderr, status) = kuna(&[
        "decompile", &map, "0x0", "--memory-map", "--types", header.to_str().unwrap(),
        "--assert", "function 0x0=pick",
        "--assert", "prototype pick u32 pick(void)",
        "--assert", "data 0x20000014 unsigned int selector",
        "--assert", "comment 0x0 picks a word",
    ]);
    assert_eq!(status, 0, "{stderr}");
    assert!(code.starts_with("u32 pick(void)"), "{code}");
    assert!(code.contains("/* picks a word */") && code.contains("[selector & 1]"), "{code}");
    let doc = json(&["functions", &map, "--memory-map", "--json", "--define-function", "0x18-0x28=start"]);
    assert_eq!(doc["functions"][1]["name"], "start", "{doc}");

    // A register an SVD file names reads by its name.
    let flash = [0x01, 0x4b, 0x18, 0x68, 0x70, 0x47, 0xc0, 0x46, 0, 0, 0, 0x40]; // ldr r3,=0x40000000; ldr r0,[r3]; bx lr
    std::fs::write(dir.path().join("mmio.bin"), flash).unwrap();
    let mmio = dir.path().join("mmio.map");
    std::fs::write(
        &mmio,
        "target ARM:LE:32:Cortex:default\nisa thumb\nregion 0x0 r-x file=mmio.bin\n\
         region 0x40000000 rw- size=0x100 volatile\nentry 0x0=status\n",
    )
    .unwrap();
    let svd = dir.path().join("dev.svd");
    std::fs::write(
        &svd,
        "<?xml version=\"1.0\"?><device><name>DEV</name><peripherals><peripheral><name>UART0</name>\
         <baseAddress>0x40000000</baseAddress><registers><register><name>SR</name>\
         <addressOffset>0x0</addressOffset><size>32</size></register></registers></peripheral></peripherals></device>",
    )
    .unwrap();
    let (code, stderr, status) = kuna(&["decompile", mmio.to_str().unwrap(), "status", "--memory-map", "--svd", svd.to_str().unwrap()]);
    assert_eq!(status, 0, "{stderr}");
    assert!(code.contains("return UART0_SR;"), "{code}");
}

/// The island image of `raw_arm_discovery` (Thumb 0x8000..0x8010, A32
/// 0x8010..0x8034, Thumb from 0x8034) as one file, or as three files of one
/// mode each, with a map whose remaining lines are `lines`.
fn island(dir: &Path, split: bool, lines: &str) -> String {
    let bytes = crate::raw_arm_discovery::island_bytes();
    let mut map = String::from("target ARM:LE:32:v7:default\n");
    if split {
        for (at, end, isa) in [(0x8000, 0x8010, "thumb"), (0x8010, 0x8034, "arm"), (0x8034, bytes.len() + 0x8000, "thumb")] {
            let file = format!("{at:x}.bin");
            std::fs::write(dir.join(&file), &bytes[at - 0x8000..end - 0x8000]).unwrap();
            map += &format!("region 0x{at:x} r-x file={file} isa={isa}\n");
        }
    } else {
        std::fs::write(dir.join("island.bin"), &bytes).unwrap();
        map += "region 0x8000 r-x file=island.bin\n";
    }
    map += lines;
    let path = dir.join(if split { "split.map" } else { "island.map" });
    std::fs::write(&path, map).unwrap();
    path.to_str().unwrap().to_owned()
}

fn rows(doc: &Value) -> Vec<(u64, &str)> {
    fn code(f: &Value) -> &str {
        f["code"].as_str().or(f["name"].as_str()).unwrap_or("")
    }
    doc["functions"].as_array().unwrap().iter().map(|f| (f["address"].as_u64().unwrap(), code(f))).collect()
}

#[test]
fn a32_islands_in_thumb_code_decode_in_their_own_mode_through_a_map() {
    let dir = tempfile::tempdir().unwrap();
    let starts = [0x8000, 0x8004, 0x8010, 0x8024, 0x802c, 0x8034];
    let check = |doc: &Value| {
        let rows = rows(doc);
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), starts, "{doc}");
        assert!(rows[2].1.contains("+ a0"), "{doc}");
        assert!(rows[3].1.contains("* 5"), "{doc}");
        assert!(rows[4].1.contains("Wait_for_interrupt"), "{doc}");
    };
    // A BLX switches the mode at its target only; isa thumb is the default.
    let map = island(dir.path(), false, "isa thumb\nentry 0x8001\n");
    check(&json(&["decompile-all", &map, "--memory-map", "--json"]));
    // Each region states its mode, and no default is needed.
    let map = island(dir.path(), true, "entry 0x8001\n");
    check(&json(&["decompile-all", &map, "--memory-map", "--json"]));
}

#[test]
fn an_entry_states_its_mode_over_the_default() {
    let dir = tempfile::tempdir().unwrap();
    // a_helper alone, reached by no flow: only its own mode places it.
    let helper = |doc: &Value| -> String {
        let rows = rows(doc);
        let row = rows.iter().find(|r| r.0 == 0x8024).unwrap_or_else(|| panic!("{doc}"));
        row.1.to_owned()
    };
    let map = island(dir.path(), false, "isa thumb\nentry 0x8024=helper arm\n");
    let doc = json(&["decompile-all", &map, "--memory-map", "--json", "--functions", "helper"]);
    assert!(helper(&doc).contains("a0 * 5"), "{doc}");
    // The same from the command line: `ADDR:arm` over the load's thumb.
    let map = island(dir.path(), false, "isa thumb\n");
    let doc = json(&["decompile-all", &map, "--memory-map", "--json", "--entry", "0x8024:arm", "--addr", "0x8024"]);
    assert!(helper(&doc).contains("a0 * 5"), "{doc}");
    // An odd entry is Thumb in an arm map: t_caller, which calls the A32 code.
    let map = island(dir.path(), false, "isa arm\nentry 0x8035\n");
    let doc = json(&["functions", &map, "--memory-map", "--json"]);
    let starts: Vec<u64> = rows(&doc).iter().map(|r| r.0).collect();
    assert!(starts.contains(&0x8034) && starts.contains(&0x8010) && starts.contains(&0x8024), "{doc}");
    // An entry may not state a mode its address contradicts.
    let map = island(dir.path(), false, "isa thumb\nentry 0x8035 arm\n");
    let (_stdout, stderr, status) = kuna(&["functions", &map, "--memory-map"]);
    assert_ne!(status, 0);
    assert!(stderr.contains("island.map:4: entry 0x8035 is a Thumb address (bit 0 set) but states arm"), "{stderr}");
}

#[test]
fn boundaries_apply_to_a_map_load() {
    let dir = tempfile::tempdir().unwrap();
    let map = island(dir.path(), false, "isa thumb\nentry 0x8001\n");
    let doc = json(&["functions", &map, "--memory-map", "--json", "--boundaries", "0x8010-0x8034=a_block"]);
    let names: Vec<(u64, &str)> = doc["functions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["address"].as_u64().unwrap(), f["name"].as_str().unwrap()))
        .collect();
    // The range is one A32 function: the starts discovery finds inside it go.
    // Nothing calls 0x8004 (`t_user`); the frame scan finds it.
    let all = [(0x8000, "sub_8000"), (0x8004, "sub_8004"), (0x8010, "a_block"), (0x8034, "sub_8034")];
    assert_eq!(names, all, "{doc}");
    assert_eq!(doc["boundaries"]["dropped_inside"], 2, "{doc}");
}

/// At 0x0 (GNU as, armv7-a): b reset; ldr pc (undef 0x3c, svc 0x40); b .; b .;
/// nop; ldr pc (irq 0x58, a Thumb literal 0x59); subs pc,lr,#4 (FIQ in place);
/// literals 0x20..0x2c; reset 0x2c, A32, `blx main`; svc 0x40 `bl svc_dispatch`
/// 0x4c, A32 `and r0,r0,#0xff`; irq 0x58, Thumb, `bl irq_dispatch` 0x68, Thumb,
/// `movs r0,#2; adds r0,#5`; main 0x6e, Thumb, `bl irq_dispatch`.
const ARMVEC: &str = "090000ea14f09fe514f09fe5feffffeafeffffea00f020e308f09fe504f05ee23c000000400000005900\
000020d09fe50d0000fb03f020e3fdffffea0ef0b0e110402de9000000eb1080fde8ff0000e21eff2fe1001000402de90f5000\
f004f8bde80f50def3048f02200530704710b50720fff7f9ff10bd";

fn armvec(dir: &Path, head: &str) -> String {
    let bytes: Vec<u8> = (0..ARMVEC.len()).step_by(2).map(|i| u8::from_str_radix(&ARMVEC[i..i + 2], 16).unwrap()).collect();
    std::fs::write(dir.join("armvec.bin"), bytes).unwrap();
    let path = dir.join("armvec.map");
    std::fs::write(&path, format!("target ARM:LE:32:v7:default\n{head}region 0x0 r-x file=armvec.bin\nvectors arm 0x0\n")).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn a_classic_arm_table_seeds_its_handlers_in_their_own_modes() {
    let dir = tempfile::tempdir().unwrap();
    // Thumb by default, so only the table places the A32 handlers.
    let map = armvec(dir.path(), "isa thumb\n");
    let doc = json(&["decompile-all", &map, "--memory-map", "--json"]);
    let names: Vec<(u64, &str)> = doc["functions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["address"].as_u64().unwrap(), f["name"].as_str().unwrap()))
        .collect();
    assert_eq!(
        names,
        [
            (0x1c, "FIQ_Handler"), (0x2c, "Reset_Handler"), (0x3c, "Undef_Handler"), (0x40, "SVC_Handler"),
            (0x4c, "sub_4c"), (0x58, "IRQ_Handler"), (0x68, "sub_68"), (0x6e, "sub_6e"),
        ],
        "{doc}"
    );
    let code = |at: u64| rows(&doc).into_iter().find(|r| r.0 == at).unwrap().1.to_owned();
    assert!(code(0x4c).contains("unsigned char sub_4c(unsigned char a0)"), "{doc}");
    assert!(code(0x68).contains("return 7;"), "{doc}");
    assert!(code(0x58).contains("sub_68()"), "{doc}");
    assert!(code(0x2c).contains("sub_6e()"), "{doc}");
    // A table-only map decodes as A32 by default and gives the same handlers.
    let map = armvec(dir.path(), "");
    let doc = json(&["functions", &map, "--memory-map", "--json"]);
    assert_eq!(doc["count"], 8, "{doc}");
}

/// At 0x0 (GNU as, armv7-a): b reset (0x40); b . four times; nop; b irq (0x30);
/// FIQ code in place at 0x1c running past the table: `mov r8,#0x40000000; ldr
/// r9,[r8]; add r9,r9,#1; str r9,[r8]; subs pc,lr,#4`; irq 0x30 A32 `blx
/// 0x44`; reset 0x40 A32 `blx 0x4a`; 0x44 Thumb `movs r0,#3; adds r0,#4; bx
/// lr`; 0x4a Thumb `bl 0x44; b 0x4a`.
const FIQVEC: &str = "0e0000eafeffffeafeffffeafeffffeafeffffea00f020e3040000ea0181a0e3009098e5019089e2009088e5\
04f05ee20f502de9020000fa0f50bde804f05ee2000000fb032004307047fff7fbfffce7";

#[test]
fn fiq_code_in_place_decodes_as_a32_past_the_table() {
    let dir = tempfile::tempdir().unwrap();
    let bytes: Vec<u8> = (0..FIQVEC.len()).step_by(2).map(|i| u8::from_str_radix(&FIQVEC[i..i + 2], 16).unwrap()).collect();
    std::fs::write(dir.path().join("fiqvec.bin"), bytes).unwrap();
    let fiq = |lines: &str, name: &str| {
        let path = dir.path().join("fiqvec.map");
        std::fs::write(&path, format!("target ARM:LE:32:v7:default\nisa thumb\nregion 0x0 r-x file=fiqvec.bin\nvectors arm 0x0\n{lines}")).unwrap();
        let doc = json(&["decompile-all", path.to_str().unwrap(), "--memory-map", "--json"]);
        let function = doc["functions"].as_array().unwrap().iter().find(|f| f["address"] == 0x1c).cloned();
        let function = function.unwrap_or_else(|| panic!("{doc}"));
        assert_eq!(function["name"], name, "{doc}");
        let code = function["code"].as_str().unwrap();
        // The whole body is A32: the counter at 0x40000000 is read, bumped and stored.
        assert!(code.contains("dat_40000000 += 1") && !code.contains("halt"), "{code}");
        assert!(doc.get("bad_instruction_functions").is_none(), "{doc}");
    };
    // The slot itself is the handler.
    fiq("", "FIQ_Handler");
    // A stated entry names it, and its stated mode holds past the eight slots.
    fiq("entry 0x1c=fiq arm\n", "fiq");
}

/// At 0x10000 (GNU as, armv7-a): stub, A32, `ldr r0,=0x1000c; bx r0`; 0x1000c
/// A32 `ldr sp,=0x40001000; bl 0x10028; bl 0x10034; ldr r0,=0x10041; bx r0`;
/// 0x10028 and 0x10034 A32 `mov r0,#n; str r0,[sp,#-4n]; bx lr`; 0x10040
/// Thumb `movs r0,#7; bl 0x10050; ldr r1,=0x10054; bx r1`; 0x10050 Thumb
/// `adds r0,#1; bx lr`; 0x10054 A32 `mov r0,#0; bl 0x10028; b 0x10054`.
const CONSTJUMP: &str = "00001fe510ff2fe10c0001000cd09fe5040000eb060000eb04009fe510ff2fe100100040410001000100a0e3\
04000de51eff2fe10200a0e308000de51eff2fe1072000f005f801490847000054000100013070470000a0e3f2ffffebfcffffea";

#[test]
fn a_register_jump_to_a_constant_reaches_code_in_the_mode_the_constant_states() {
    let dir = tempfile::tempdir().unwrap();
    let bytes: Vec<u8> = (0..CONSTJUMP.len()).step_by(2).map(|i| u8::from_str_radix(&CONSTJUMP[i..i + 2], 16).unwrap()).collect();
    std::fs::write(dir.path().join("stub.bin"), &bytes).unwrap();
    // Each target of a jump through a loaded register is a function in its mode.
    let starts = [0x10000, 0x1000c, 0x10028, 0x10034, 0x10040, 0x10050, 0x10054];
    let check = |doc: &Value, starts: &[u64]| {
        let rows = rows(doc);
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), starts, "{doc}");
        assert!(rows.iter().all(|r| !r.1.contains("halt")), "{doc}");
        assert!(doc.get("bad_instruction_functions").is_none(), "{doc}");
        let code = |at: u64| rows.iter().find(|r| r.0 == at).unwrap().1;
        // Thumb main and the A32 tail it jumps to each call what they should.
        assert!(code(0x10040).contains("sub_10050"), "{doc}");
        assert!(code(0x10054).contains("sub_10028"), "{doc}");
    };
    // A32 to A32 (an even constant) and A32 to Thumb in a Thumb map; Thumb to
    // A32 (0x10054, reached by a Thumb `bx r1`) in an A32 one. Read-only code
    // folds the literals, so the stub names its A32 continuation.
    for head in ["isa thumb\nentry 0x10000=stub arm\n", "isa arm\nentry 0x10000=stub\n"] {
        let path = dir.path().join("stub.map");
        std::fs::write(&path, format!("target ARM:LE:32:v7:default\nregion 0x10000 r-x file=stub.bin\n{head}")).unwrap();
        let doc = json(&["decompile-all", path.to_str().unwrap(), "--memory-map", "--json"]);
        check(&doc, &starts);
        let (stub, next) = (rows(&doc)[0].1.to_owned(), rows(&doc)[1].1.to_owned());
        assert!(stub.contains("sub_1000c()"), "{stub}");
        assert!(next.contains("sub_10028") && next.contains("sub_10034") && next.contains("sub_10040"), "{next}");
    }
    // A raw image of the same bytes lists the same functions.
    let raw = dir.path().join("stub.bin");
    let args = ["--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "thumb", "--entry", "0x10000:arm"];
    check(&json(&[&["decompile-all", raw.to_str().unwrap(), "--json"][..], &args].concat()), &starts);
    // A stripped ELF whose entry is the stub too, except that its
    // `funcstart_patterns` pass folds the continuation the stub's body runs
    // through into the stub.
    let elf = dir.path().join("stub.elf");
    std::fs::write(&elf, arm_images::elf(&bytes, &[], &[])).unwrap();
    let doc = json(&["decompile-all", elf.to_str().unwrap(), "--json"]);
    check(&doc, &[0x10000, 0x10028, 0x10034, 0x10040, 0x10050, 0x10054]);
    assert!(rows(&doc)[0].1.contains("sub_10034"), "{doc}");
}

/// `--entry` on a raw image declares a function there for the commands that
/// read one, as it does for `functions`.
#[test]
fn raw_image_commands_take_entry() {
    let dir = tempfile::tempdir().unwrap();
    // 8051: LCALL 0x1006; RET; then the callee MOV R7,#5; RET at 0x1006.
    let raw = dir.path().join("code.bin");
    std::fs::write(&raw, [0x12, 0x10, 0x06, 0x22, 0x00, 0x00, 0x7f, 0x05, 0x22]).unwrap();
    let raw = raw.to_str().unwrap();
    let load = ["--raw-image", "--target", "8051:BE:16:default", "--base", "0x1000", "--entry", "0x1006"];
    for command in ["disassemble", "read", "raw-pcode"] {
        let out = ok(&[&[command, raw, "0x1006", "--addr"][..], &load].concat());
        assert!(!out.is_empty(), "{command}");
    }
    let (_stdout, stderr, status) = kuna(&["xrefs", raw, "--to", "0x1006", "--entry", "0x1006"]);
    assert_ne!(status, 0);
    assert!(stderr.contains("--entry requires --memory-map"), "{stderr}");
}

/// An 8051 overlay at 0x1000 calls a ROM routine at 0x40 that no file holds.
/// The `absent` region makes the routine a named external: its calls print
/// its name and the whole run reports it as one, not as an unmapped entry.
#[test]
fn an_absent_region_holds_named_externals() {
    let dir = tempfile::tempdir().unwrap();
    // MOV R7,#5; LCALL 0x0040; MOV P1,A; RET
    std::fs::write(dir.path().join("ovl.bin"), [0x7f, 0x05, 0x12, 0x00, 0x40, 0xf5, 0x90, 0x22]).unwrap();
    let map = dir.path().join("ovl.map");
    std::fs::write(
        &map,
        "target 8051:BE:16:default\nregion 0x0 r-x size=0x1000 absent name=rom\n\
         region 0x1000 r-x file=ovl.bin\nentry 0x1000\nentry 0x40=rom_get\n",
    )
    .unwrap();
    let doc = json(&["decompile-all", map.to_str().unwrap(), "--memory-map", "--json"]);
    let functions = doc["functions"].as_array().unwrap();
    let external = functions.iter().find(|f| f["name"] == "rom_get").expect("rom_get listed");
    assert!(external["error"].as_str().unwrap().starts_with("external:"), "{external}");
    let caller = functions.iter().find(|f| f["address"] == 0x1000).expect("overlay entry");
    assert!(caller["code"].as_str().unwrap().contains("rom_get("), "{caller}");
}

/// A `prototype` at an address in an `absent` region declares the routine
/// there under the declared name, without a map `entry` or `function` line.
#[test]
fn a_prototype_names_an_absent_routine() {
    let dir = tempfile::tempdir().unwrap();
    // MOV R7,#5; LCALL 0x0040; MOV P1,A; RET
    std::fs::write(dir.path().join("ovl.bin"), [0x7f, 0x05, 0x12, 0x00, 0x40, 0xf5, 0x90, 0x22]).unwrap();
    let map = dir.path().join("ovl.map");
    std::fs::write(
        &map,
        "target 8051:BE:16:default:keil\nregion 0x0 r-x size=0x1000 absent name=rom\n\
         region 0x1000 r-x file=ovl.bin\nentry 0x1000\n",
    )
    .unwrap();
    let doc = json(&[
        "decompile-all",
        map.to_str().unwrap(),
        "--memory-map",
        "--json",
        "--assert",
        "prototype 0x40 char rom_get(char n)",
    ]);
    let caller = doc["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["address"] == 0x1000)
        .expect("overlay entry");
    assert!(caller["code"].as_str().unwrap().contains("rom_get("), "{caller}");
}

/// At 0x10000 (GNU as, cortex-a7): A32 stub `ldr sp,=..; bl 1f; b .; 1: ldr
/// r3,=0x1001d; bx r3`; 0x1001c Thumb `push {r4,lr}; bl 0x10040; mov r4,r0; bl
/// 0x10036; add r4,r0; bl 0x10032; add r0,r4; pop {r4,pc}`; 0x10032 Thumb
/// `movs r0,#7; bx lr`; 0x10036 the veneer `ldr r3,=0x1005c; bx r3`; 0x10040
/// Thumb `subs r0,#1; cmp r0,#2; bhi 1f; tbb [pc,r0]` with cases 11, 22 and 33,
/// the last two past the `1: bx lr`; 0x1005c A32 `add r0,r0,#1; bx lr`. Nothing
/// reaches the Thumb code after it: 0x10064 `push {r4,lr}; mov r0,#3; bl
/// 0x10078; add r0,#2; pop {r4,pc}`; 0x10070 `add r0,#9; lsl r0,#1; bx lr`, only
/// branched to; 0x10078 `add r0,#1; b.w 0x10070`.
const VENEER: &str = "0cd09fe5000000ebfeffffea04309fe513ff2fe1001000401d00010010b500f00ff8040000f007f8241800f002f8001910bd\
07207047014b184770475c0001000138022804d8dfe800f0020406000b207047162070472120fae700bf010080e21eff2fe1\
10b5032000f006f8023010bd09304000704700bf0130fff7f9bf00bf";

#[test]
fn a_thumb_function_keeps_its_mode_past_a_veneer_call_and_into_table_cases() {
    let dir = tempfile::tempdir().unwrap();
    let bytes: Vec<u8> = (0..VENEER.len()).step_by(2).map(|i| u8::from_str_radix(&VENEER[i..i + 2], 16).unwrap()).collect();
    let raw = dir.path().join("veneer.bin");
    std::fs::write(&raw, &bytes).unwrap();
    let doc = json(&[
        "decompile-all", raw.to_str().unwrap(), "--json", "--raw-image", "--target", "ARM:LE:32:v7:default",
        "--base", "0x10000", "--isa", "arm", "--entry", "0x10000",
    ]);
    let rows = rows(&doc);
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [0x10000, 0x1000c, 0x1001c, 0x10032, 0x10036, 0x10040, 0x1005c, 0x10078], "{doc}");
    let code = |at: u64| rows.iter().find(|r| r.0 == at).unwrap().1;
    // The veneer returns through its A32 target, so the call after it is seen.
    assert!(code(0x1001c).contains("sub_10032") && !code(0x1001c).contains("halt"), "{}", code(0x1001c));
    // The cases past the function's last directly reached instruction are Thumb.
    let table = code(0x10040);
    assert!(table.contains("0x16") && table.contains("0x21") && !table.contains("halt"), "{table}");
    // Code no seed reaches is swept in the mode its bytes show, not in the
    // stub's, and a branch back out of it keeps that mode.
    assert!(code(0x10078).contains("+ 10") && !code(0x10078).contains("halt"), "{}", code(0x10078));
}
