// SPDX-License-Identifier: LGPL-2.1-or-later
// Part of the Rust port of CanFestival objdictgen; see lib.rs for copyright.

mod common;

use canopen_dictator_canfestival::{dcf, gen_c};
use canopen_dictator_core::model::Access;

/// Lines to compare: no times/dates, none `skip` rejects, and the
/// `UserMapping=` JSON parsed (key order free: serde_json maps compare so).
fn comparable(text: &str, skip: impl Fn(&str) -> bool) -> Vec<(String, Option<serde_json::Value>)> {
    let time = [
        "CreationTime=",
        "CreationDate=",
        "ModificationTime=",
        "ModificationDate=",
    ];
    text.lines()
        .filter(|l| !time.iter().any(|t| l.starts_with(t)) && !skip(l))
        .map(|l| match l.strip_prefix("UserMapping=") {
            Some(json) => (String::new(), Some(serde_json::from_str(json).unwrap())),
            None => (l.to_string(), None),
        })
        .collect()
}

#[test]
fn imported_dcf_generates_the_reference_c() {
    let mut import = dcf::load(&common::asset("example.dcf")).unwrap();
    // Upstream GenerateDCFContent drops this index-level parameter.
    import.od.objects.get_mut(&0x2102).unwrap().callback = true;
    // Upstream DCF has no per-entry buffer_size.
    for (index, sub, size) in [(0x200B, 0, 16), (0x2101, 6, 12)] {
        import.od.objects.get_mut(&index).unwrap().subs[sub].string_length_min = size;
    }
    let (c, h) = gen_c::generate(&import.od, "ObjDict.h").unwrap();
    let reference_h = common::read_asset("ObjDict.h").replace(
        "extern const CONSTSTORE UNS16 ExampleDevice_Demo_constant;",
        "extern UNS16 ExampleDevice_Demo_constant;",
    );
    common::assert_same_tokens(&h, &reference_h, "ObjDict.h");
    let reference_c = common::read_asset("ObjDict.c")
        .replace(
            "const CONSTSTORE UNS16 ExampleDevice_Demo_constant",
            "UNS16 ExampleDevice_Demo_constant",
        )
        // example.dcf has ro: upstream's EDS import maps CONST to ro.
        .replace(
            "{ CONST, uint16, sizeof (UNS16), .pObjectConst=&ExampleDevice_Demo_constant }",
            "{ RO, uint16, sizeof (UNS16), .pObject=&ExampleDevice_Demo_constant }",
        );
    common::assert_same_tokens(&c, &reference_c, "ObjDict.c");
}

#[test]
fn imported_dcf_generates_the_upstream_reference_c() {
    let mut import = dcf::load(&common::asset("example.dcf")).unwrap();
    import.od.objects.get_mut(&0x2102).unwrap().callback = true;
    // Upstream gen_cfile fails on a REAL value-range type: made without them.
    for (index, sub) in [(0x2009, 0), (0x2102, 1)] {
        let real32 = &mut import.od.objects.get_mut(&index).unwrap().subs[sub];
        (real32.min, real32.max) = (String::new(), String::new());
    }
    let (c, h) = gen_c::generate_upstream(&import.od, "ObjDict.h").unwrap();
    common::assert_same_tokens(&h, &common::read_asset("upstream/ObjDict.h"), "ObjDict.h");
    // Dictator leaves out the `(UNS8*)` cast on array definitions (not valid C).
    let reference_c = common::read_asset("upstream/ObjDict.c").replace("] = (UNS8*)\"", "] = \"");
    // Like gen_cfile, upstream mode leaves the node name off mapped callback tables.
    common::assert_same_tokens(&common::prefix_callbacks(&c), &reference_c, "ObjDict.c");
}

#[test]
fn project_exports_the_reference_dcf() {
    let mut project = common::canfestival_project();
    project.device.description.clear();
    for object in project.objects.values_mut() {
        object.description.clear();
        for sub in &mut object.subs {
            sub.description.clear();
        }
    }
    let constant = project.objects.get_mut(&0x200F).unwrap();
    constant.subs[0].access = Access::Ro; // Upstream's EDS import maps CONST to ro.
    let generated = dcf::generate(&project, "example.dcf").unwrap();
    // 0x1008..=0x100A are const in co_stack's DS-301 table, ro in upstream's.
    let mut table_const = false;
    let generated = generated
        .lines()
        .map(|line| {
            if line.starts_with('[') {
                table_const = matches!(line, "[1008]" | "[1009]" | "[100A]");
            }
            if table_const && line == "AccessType=const" {
                "AccessType=ro"
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let ours = comparable(&generated, |l| l.starts_with("0x2102="));
    let theirs = comparable(&common::read_asset("example.dcf"), |_| false);
    for (n, (a, b)) in ours.iter().zip(&theirs).enumerate() {
        assert_eq!(a, b, "line {}", n + 1);
    }
    assert_eq!(ours.len(), theirs.len());
}

#[test]
fn upstream_dcf_round_trips() {
    let path = env!("CARGO_MANIFEST_DIR").to_owned() + "/tests/data/TestSlave.dcf";
    let original = std::fs::read_to_string(path).unwrap();
    let imported = dcf::parse(&original).unwrap();
    let generated = dcf::generate(&imported.od, "TestSlave.dcf").unwrap();
    // Params entries with no truthy value: upstream keeps {}, the project can't.
    let skip = |l: &str| l.starts_with("0x1802,0x04=") || l.starts_with("0x2000={");
    assert_eq!(comparable(&generated, skip), comparable(&original, skip));
}

#[test]
fn export_is_stable_and_reimports() {
    let project = common::canfestival_project();
    let first = dcf::generate(&project, "example.dcf").unwrap();
    let imported = dcf::parse(&first).unwrap();
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
    let second = dcf::generate(&imported.od, "example.dcf").unwrap();
    assert_eq!(first, second);
    let again = dcf::parse(&second).unwrap();
    assert_eq!(again.od.objects, imported.od.objects);
    assert_eq!(again.od.canfestival, imported.od.canfestival);
}
