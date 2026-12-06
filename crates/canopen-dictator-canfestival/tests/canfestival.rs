// SPDX-License-Identifier: LGPL-2.1-or-later
// Part of the Rust port of CanFestival objdictgen; see lib.rs for copyright.

mod common;

use canopen_dictator_canfestival::{dcf, gen_c, od};
use canopen_dictator_core::model::{Access, DataType, ObjectDictionary};

/// `ObjDict.c/.h` were made by CanFestival's gen_cfile from `example.od`,
/// which objdictedit imported from `example.eds` (see assets/example).
#[test]
fn c_and_header_match_canfestival_output() {
    let (c, h) = gen_c::generate(&common::canfestival_project(), "ObjDict.h").unwrap();
    common::assert_same_tokens(&h, &common::read_asset("ObjDict.h"), "ObjDict.h");
    common::assert_same_tokens(&c, &common::read_asset("ObjDict.c"), "ObjDict.c");
}

#[test]
fn no_access_object_is_left_out_of_c() {
    let mut od = common::canfestival_project();
    let (c, _) = gen_c::generate(&od, "ObjDict.h").unwrap();
    assert!(c.contains("Index2000"));
    od.objects.get_mut(&0x2000).unwrap().subs[0].access = Access::No;
    let (c, _) = gen_c::generate(&od, "ObjDict.h").unwrap();
    assert!(!c.contains("Index2000"), "{c}");
}

/// The checked-in example keeps a UNICODE_STRING object (0x200D), which
/// CanFestival has no C type for: the export names it and says how to get
/// past it. Disabled, the rest exports (DOMAIN 0x200E without a default is
/// fine for the generator).
#[test]
fn unicode_string_object_is_named_and_can_be_disabled() {
    let mut od = canopen_dictator_core::project::load(&common::asset("example.objdict")).unwrap();
    let err = gen_c::generate(&od, "ObjDict.h").unwrap_err().to_string();
    assert!(
        err.contains("0x200D Demo unicode string (UNICODE_STRING)"),
        "{err}"
    );
    assert!(err.contains("disabled = true"), "{err}");
    assert!(!err.contains("!!!"), "{err}");

    od.objects.get_mut(&0x200D).unwrap().disabled = true;
    gen_c::generate(&od, "ObjDict.h").unwrap();
}

#[test]
fn odd_integer_types_generate_co_stack_and_upstream_c() {
    let mut od = common::canfestival_project();
    let record = od.objects.get_mut(&0x2101).unwrap();
    record.subs[1].data_type = DataType::U24;
    record.subs[2].data_type = DataType::I40;
    let (c, h) = gen_c::generate(&od, "ObjDict.h").unwrap();
    let both = format!("{c}\n{h}");
    assert!(
        both.contains("UNS24 ExampleDevice_Demo_record_Status"),
        "{both}"
    );
    assert!(
        both.contains("INTEGER40 ExampleDevice_Demo_record_Position"),
        "{both}"
    );
    assert!(both.contains("uint24, sizeof (UNS24)"), "{both}");
    assert!(both.contains("int40, sizeof (INTEGER40)"), "{both}");
    let (upstream, upstream_h) = gen_c::generate_upstream(&od, "ObjDict.h").unwrap();
    assert!(format!("{upstream}\n{upstream_h}").contains("cf_uint24, sizeof (UNS24)"));
}

#[test]
fn time_of_day_object_is_refused() {
    let mut od = common::canfestival_project();
    let object = od.objects.get_mut(&0x2000).unwrap();
    object.subs[0].data_type = DataType::TimeOfDay;
    let err = gen_c::generate(&od, "ObjDict.h").unwrap_err().to_string();
    assert!(err.contains("CanFestival has no C type"), "{err}");
    assert!(err.contains("0x2000 Demo boolean (TIME_OF_DAY)"), "{err}");
}

#[test]
fn odd_types_round_trip_through_od_and_dcf() {
    let mut project = common::canfestival_project();
    let record = project.objects.get_mut(&0x2101).unwrap();
    for (sub, t, default) in [
        (1, DataType::U24, "0xABCDEF"),
        (2, DataType::I40, "-5"),
        (3, DataType::TimeOfDay, "0x000000000123"),
    ] {
        record.subs[sub].data_type = t;
        record.subs[sub].default = default.into();
    }
    // Type and default only: PDO direction and limits don't survive these formats.
    let typed = |o: &ObjectDictionary| -> Vec<_> {
        o.objects[&0x2101].subs[1..4]
            .iter()
            .map(|s| (s.data_type, s.default.clone()))
            .collect()
    };
    let via_od = od::parse(&od::generate(&project).unwrap()).unwrap().od;
    let via_dcf = dcf::parse(&dcf::generate(&project, "example.dcf").unwrap())
        .unwrap()
        .od;
    assert_eq!(typed(&via_od), typed(&project));
    assert_eq!(typed(&via_dcf), typed(&project));
}

/// The node name prefixes every C name, so it must be a C identifier.
#[test]
fn node_name_must_be_a_c_identifier() {
    let mut od = common::canfestival_project();
    for name in ["", "My Node", "1Node", "Nodé"] {
        od.canfestival.node_name = name.into();
        let err = gen_c::generate(&od, "ObjDict.h").unwrap_err().to_string();
        assert!(err.contains(&format!("node name {name:?}")), "{err}");
        assert!(err.contains("`node_name` in the project file"), "{err}");
    }
    od.canfestival.node_name = "_Node1".into();
    gen_c::generate(&od, "ObjDict.h").unwrap();
}
