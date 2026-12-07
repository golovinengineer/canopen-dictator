// SPDX-License-Identifier: LGPL-2.1-or-later
// Part of the Rust port of CanFestival objdictgen; see lib.rs for copyright.

//! A DS-401 master with DS-302, made by CanFestival (`data/profiles/chain.py`).

mod common;

use canopen_dictator_canfestival::{dcf, ds301, gen_c, od};
use canopen_dictator_core::model::*;

fn data(name: &str) -> String {
    let path = format!("{}/tests/data/profiles/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

/// A reference `.c`, with gen_cfile's comments on BOOLEAN values as numbers.
fn c_reference(name: &str) -> String {
    data(name)
        .replace("/* True */", "/* 1 */")
        .replace("/* False */", "/* 0 */")
}

fn imported(import: od::Import) -> ObjectDictionary {
    assert!(import.warnings.is_empty(), "{:?}", import.warnings);
    let cf = &import.od.canfestival;
    assert_eq!((cf.profile.as_str(), cf.ds302), ("DS-401", true));
    import.od
}

#[test]
fn od_generates_the_co_stack_reference() {
    let od = imported(od::parse(&data("profiles.od")).unwrap());
    assert_eq!(od.objects[&0x6021].name, "Read Input Bit 0x81 to 0x100");
    assert_eq!(od.objects[&0x6000].kind, ObjectKind::Array);
    let (c, h) = gen_c::generate(&od, "ObjDict.h").unwrap();
    common::assert_same_tokens(&h, &data("co_stack/ObjDict.h"), "ObjDict.h");
    // co_stack's gen_cfile leaves out the cast, a -Wpointer-sign warning.
    let c = c.replace("(UNS8*)\"", "\"");
    common::assert_same_tokens(&c, &c_reference("co_stack/ObjDict.c"), "ObjDict.c");
}

#[test]
fn dcf_generates_the_upstream_reference() {
    let od = imported(dcf::parse(&data("profiles.dcf")).unwrap());
    let (c, h) = gen_c::generate_upstream(&od, "ObjDict.h").unwrap();
    common::assert_same_tokens(&h, &data("upstream/ObjDict.h"), "ObjDict.h");
    let reference = c_reference("upstream/ObjDict.c");
    common::assert_same_tokens(&c, &reference, "ObjDict.c");
}

#[test]
fn dcf_export_matches_the_reference() {
    let reference = data("profiles.dcf");
    let od = imported(dcf::parse(&reference).unwrap());
    let ours = dcf::generate(&od, "profiles.dcf").unwrap();
    let lines = |t: &str| -> Vec<String> {
        let time = |l: &&str| !l.contains("Time=") && !l.contains("Date=");
        t.lines().filter(time).map(Into::into).collect()
    };
    // Upstream writes DOMAIN text as is, Dictator as the hex it's read back from.
    let reference = reference
        .replace("DefaultValue=xyz\n", "DefaultValue=78797a\n")
        .replace("DefaultValue=xy\n", "DefaultValue=7879\n");
    assert_eq!(lines(&ours), lines(&reference));
}

/// A project's own names and types give way to the profile's only when it is
/// set, and a different kind of object is refused.
#[test]
fn profile_is_opt_in() {
    let mut od = ObjectDictionary::new_default();
    od.canfestival.node_name = "Dev".into();
    let mut object = Object::new("My word", ObjectKind::Var);
    object.subs[0].data_type = DataType::U32;
    od.objects.insert(0x6040, object);
    let header = |od: &ObjectDictionary| gen_c::generate(od, "ObjDict.h").map(|(_, h)| h);
    assert!(header(&od).unwrap().contains("UNS32 Dev_My_word;"));
    od.canfestival.profile = "DS-402".into();
    assert!(header(&od).unwrap().contains("UNS16 Dev_Controlword;"));
    od.canfestival.profile = "DS-418".into();
    let err = header(&od).unwrap_err().to_string();
    assert!(err.contains("\"Vehicle Serial Number\""), "{err}");
}

#[test]
fn every_profile_has_a_table_and_indexes_step() {
    let mut cf = CfSettings::default();
    for profile in CF_PROFILES {
        cf.profile = profile.into();
        let first = (0x6000..=0x9FFF).find_map(|i| ds301::lookup(&cf, i));
        assert!(first.is_some(), "{profile}");
    }
    cf.profile = "DS-404".into();
    let second = ds301::lookup(&cf, 0x6510).unwrap();
    assert_eq!(second.index, 0x6500);
    assert_eq!(ds301::entry_name(second, 0x6510), "AL 2 Input Value");
    assert!(ds301::lookup(&cf, 0x6511).is_none());
    assert!(ds301::lookup(&cf, 0x6600).is_none_or(|e| e.index != 0x6500));
}

/// A file whose profile isn't Dictator's keeps its objects, not the profile.
#[test]
fn other_profiles_are_not_kept() {
    for (from, to) in [("DS-401", "DS-999"), ("Read Inputs 8 Bit", "Inputs")] {
        let import = od::parse(&data("profiles.od").replace(from, to)).unwrap();
        assert_eq!(import.od.canfestival.profile, "");
        assert!(import.od.canfestival.ds302);
        assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
        assert!(import.od.objects.contains_key(&0x6000));
    }
}

/// A `.dcf` whose sections contradict the profile keeps its own definitions.
#[test]
fn dcf_that_contradicts_its_profile_keeps_its_objects() {
    let sub = |i: u8, ty: u8| {
        format!("[607Dsub{i}]\nParameterName=S{i}\nObjectType=7\nDataType={ty}\nAccessType=rw\n")
    };
    let list = "[607D]\nParameterName=Limit\nObjectType=8\nSubNumber=3\n".to_string();
    let var = "[607D]\nParameterName=Limit\nObjectType=7\nDataType=4\nAccessType=rw\n".to_string();
    let parse = |object: String| {
        dcf::parse(&format!("[CanFestivalNode]\nProfileName=DS-402\n{object}")).unwrap()
    };
    let count = sub(0, 5);
    let good = parse(list.clone() + &count + &sub(1, 4) + &sub(2, 4));
    assert_eq!(good.od.canfestival.profile, "DS-402");
    assert_eq!(good.od.objects[&0x607D].name, "Software position limit");
    let extra = list.clone() + &count + &sub(1, 4) + &sub(2, 4) + &sub(3, 4);
    for object in [extra, list + &count + &sub(1, 7), var] {
        let import = parse(object);
        assert_eq!(import.od.canfestival.profile, "");
        assert_eq!(import.od.objects[&0x607D].name, "Limit");
        assert_eq!(import.warnings.len(), 1, "{:?}", import.warnings);
    }
}

fn project(profile: &str, objects: &[(u16, DataType, &str)]) -> ObjectDictionary {
    let mut od = ObjectDictionary::new_default();
    od.canfestival.node_name = "Dev".into();
    od.canfestival.profile = profile.into();
    for &(index, t, default) in objects {
        let mut object = Object::new(&format!("O{index:X}"), ObjectKind::Var);
        object.subs[0].data_type = t;
        object.subs[0].default = default.into();
        od.objects.insert(index, object);
    }
    od
}

/// CanFestival's DS-402 has 0x608A as REAL32, CiA 402 as UNSIGNED8.
#[test]
fn defaults_take_the_table_type() {
    let od = project("DS-402", &[(0x608A, DataType::U8, "0x10")]);
    let (c, _) = gen_c::generate(&od, "ObjDict.h").unwrap();
    assert!(c.contains("REAL32 Dev_Position_dimention_index = 16.000000;"));
    let again = od::parse(&od::generate(&od).unwrap()).unwrap().od;
    assert_eq!(again.objects[&0x608A].subs[0].default, "16.0");

    let od = project("DS-402", &[(0x6040, DataType::U32, "0x12345")]);
    let err = gen_c::generate(&od, "ObjDict.h").unwrap_err().to_string();
    assert!(err.contains("does not fit UNSIGNED16"), "{err}");
}

#[test]
fn duplicate_variables_are_refused() {
    let i16 = DataType::I16;
    let od = project("DS-410", &[(0x6020, i16, ""), (0x6023, i16, "")]);
    let err = gen_c::generate(&od, "ObjDict.h").unwrap_err().to_string();
    assert!(err.contains("0x6020 and 0x6023"), "{err}");
}
