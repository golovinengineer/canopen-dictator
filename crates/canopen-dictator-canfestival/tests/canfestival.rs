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

/// A limit at the type's own bound gets no comparison, a missing one is
/// that bound, a large real is a valid C double, and strings and DS-301
/// table objects (whose `.od` type is fixed) have no value-range types.
#[test]
fn limits_become_value_range_checks() {
    let mut od = common::canfestival_project();
    od.objects.get_mut(&0x2001).unwrap().subs[0].min = "-128".into();
    od.objects.get_mut(&0x2005).unwrap().subs[0].max = "100".into();
    let string = &mut od.objects.get_mut(&0x200B).unwrap().subs[0];
    (string.min, string.max) = ("a".into(), "z".into());
    od.objects.get_mut(&0x200A).unwrap().subs[0].max = "1e20".into();
    od.objects.get_mut(&0x1017).unwrap().subs[0].max = "1000".into();
    let (c, _) = gen_c::generate(&od, "ObjDict.h").unwrap();
    let case = |k: u8| {
        let after = c
            .split(&format!("case ExampleDevice_valueRange_{k}:"))
            .nth(1);
        after.unwrap().split("break;").next().unwrap().to_string()
    };
    assert!(case(1).contains("> (INTEGER8)10)"), "{}", case(1));
    assert!(!case(1).contains("OD_VALUE_TOO_LOW"), "{}", case(1));
    assert!(case(2).contains("ignored because of unsigned type"));
    assert!(case(2).contains("> (UNS8)100) return OD_VALUE_TOO_HIGH;"));
    assert!(c.contains("> (REAL64)1e20) return OD_VALUE_TOO_HIGH;"));
    // The example's six types, 0x2005 and 0x200A added.
    assert!(c.contains("#define ExampleDevice_valueRange_8 0xA7"));
    assert!(!c.contains("ExampleDevice_valueRange_9"));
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
/// past it. Disabled, the rest exports.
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
    let err = gen_c::generate(&od, "ObjDict.h").unwrap_err().to_string();
    assert!(err.contains("0x200E \"Demo domain\""), "{err}");
    assert!(err.contains("mapped DOMAIN needs a default value"), "{err}");
}

/// co_stack: a string's room is CO_stringLengthMin, at least the value; an
/// identical string ARRAY's elements get the longest room, each subindex its
/// own (else DefaultStringSize, 10); a mapped DOMAIN without a default is
/// refused.
#[test]
fn string_array_rooms_and_domain_defaults_are_checked() {
    use canopen_dictator_canfestival::{ds301, node};
    let mut od = common::canfestival_project();
    let mut node = node::CfNode::from_model(&od).unwrap();
    let array = node.entries.get_mut(&0x2100).unwrap();
    array.structure |= ds301::OD_IDENTICAL_SUBINDEXES;
    for (i, sub) in array.subs.iter_mut().enumerate().skip(1) {
        sub.data_type = DataType::VisibleString;
        sub.value = node::Value::Str(format!("v{i}"));
    }
    array.subs[1].string_size = 12;
    let (c, _) = gen_c::generate_from_node(&node, "ObjDict.h", false).unwrap();
    assert!(c.contains("char ExampleDevice_Demo_array[][12]"), "{c}");
    assert!(c.contains("visible_string, 12, .pObject=&ExampleDevice_Demo_array[0]"));
    assert!(c.contains("visible_string, 10, .pObject=&ExampleDevice_Demo_array[1]"));

    // A room shorter than the value still holds it ("hello").
    od.objects.get_mut(&0x200B).unwrap().subs[0].string_length_min = 2;
    let (c, _) = gen_c::generate(&od, "ObjDict.h").unwrap();
    assert!(
        c.contains("char ExampleDevice_Demo_visible_string[5]"),
        "{c}"
    );

    od.objects.get_mut(&0x200E).unwrap().disabled = false;
    let err = gen_c::generate(&od, "ObjDict.h").unwrap_err().to_string();
    assert!(err.contains("0x200E \"Demo domain\""), "{err}");
}

#[test]
fn odd_integer_types_generate_co_stack_and_upstream_c() {
    let mut od = common::canfestival_project();
    let record = od.objects.get_mut(&0x2101).unwrap();
    record.subs[1].data_type = DataType::U24;
    record.subs[2].data_type = DataType::I40;
    // Without its limits, else its entry would name a value-range type.
    (record.subs[2].min, record.subs[2].max) = (String::new(), String::new());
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
