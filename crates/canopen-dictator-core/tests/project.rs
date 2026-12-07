// SPDX-License-Identifier: MIT OR Apache-2.0

mod common;

use canopen_dictator_core::model::*;
use canopen_dictator_core::project;

#[test]
fn toml_round_trip_is_lossless_and_stable() {
    let od = common::sample_project();
    let text = project::to_toml(&od);
    let back = project::from_toml(&text).unwrap();
    assert_eq!(od, back);
    assert_eq!(text, project::to_toml(&back));
}

#[test]
fn odd_types_round_trip_through_project() {
    let mut od = common::sample_project();
    let record = od.objects.get_mut(&0x2102).unwrap();
    record.subs[1].data_type = DataType::U24;
    record.subs[2].data_type = DataType::I40;
    record.subs[3].data_type = DataType::TimeOfDay;
    let text = project::to_toml(&od);
    assert!(text.contains("type = \"u24\"") && text.contains("type = \"time_of_day\""));
    assert_eq!(project::from_toml(&text).unwrap(), od);
}

#[test]
fn no_access_round_trips() {
    let mut od = common::sample_project();
    od.objects.get_mut(&0x2000).unwrap().subs[0].access = Access::No;
    let text = project::to_toml(&od);
    assert!(text.contains("access = \"no\""));
    assert_eq!(project::from_toml(&text).unwrap(), od);
}

#[test]
fn without_no_access_drops_whole_objects_and_refuses_inconsistent_ones() {
    let mut od = ObjectDictionary::new_default();
    let mut hidden = Object::new("Hidden", ObjectKind::Record);
    hidden.subs[0].access = Access::No;
    hidden
        .subs
        .push(SubObject::new(1, "Value", DataType::U16, Access::No));
    od.objects.insert(0x2000, hidden);
    let (copy, warnings) = od.without_no_access().unwrap();
    assert!(copy.objects[&0x2000].disabled);
    assert_eq!(
        warnings,
        ["0x2000 Hidden: no access, left out of EDS, DCF and CanFestival exports"]
    );

    od.objects.get_mut(&0x2000).unwrap().subs[1].access = Access::Rw;
    assert!(
        od.without_no_access()
            .unwrap_err()
            .to_string()
            .contains("only some sub-indexes")
    );
}

#[test]
fn without_no_access_refuses_pdo_mapping_of_dropped_object() {
    let mut od = ObjectDictionary::new_default();
    let mut hidden = Object::new("Hidden", ObjectKind::Var);
    hidden.subs[0].access = Access::No;
    od.objects.insert(0x2000, hidden);
    let mut pdo = Object::new("TPDO mapping", ObjectKind::Record);
    pdo.subs
        .push(SubObject::new(1, "Mapped", DataType::U32, Access::Rw));
    pdo.subs[1].default = "0x20000010".into();
    od.objects.insert(0x1A00, pdo);
    let err = od.without_no_access().unwrap_err().to_string();
    assert!(
        err.contains("0x2000 Hidden") && err.contains("PDO mapping 0x1A00 maps it"),
        "{err}"
    );
}

#[test]
fn export_setup_round_trips() {
    let mut od = common::sample_project();
    od.export = ExportSetup {
        stack: Some(Stack::CanopenNode),
        c: "generated/OD.c".into(),
        od: "generated/device.od".into(),
        dcf: "generated/device.dcf".into(),
        eds: "generated/device.eds".into(),
        cia_dcf: "generated/device-cia.dcf".into(),
        md: "docs/device.md".into(),
        xdd: "generated/device.xdd".into(),
    };
    let text = project::to_toml(&od);
    assert!(text.contains(
        "[export]\nstack = \"canopennode\"\nc = \"generated/OD.c\"\nod = \"generated/device.od\"\ndcf = \"generated/device.dcf\"\neds = \"generated/device.eds\"\ncia_dcf = \"generated/device-cia.dcf\"\nmd = \"docs/device.md\"\nxdd = \"generated/device.xdd\"\n"
    ));
    assert_eq!(project::from_toml(&text).unwrap().export, od.export);
}

#[test]
fn boot_up_flags_and_obj_flags_round_trip() {
    let mut od = common::sample_project();
    od.device.boot_up_master = true;
    od.device.boot_up_slave = true;
    od.objects.get_mut(&0x2005).unwrap().obj_flags = 3;
    let text = project::to_toml(&od);
    assert!(text.contains("boot_up_master = true\nboot_up_slave = true\n"));
    assert!(text.contains("obj_flags = 3\n"));
    assert!(text.starts_with("format = 2\n"));
    assert_eq!(project::from_toml(&text).unwrap(), od);
    let plain = project::to_toml(&common::sample_project());
    assert!(!plain.contains("boot_up_") && !plain.contains("obj_flags"));
    assert!(plain.starts_with("format = 1\n"));
}

#[test]
fn canfestival_profiles_round_trip_and_use_format_three() {
    let mut od = common::sample_project();
    od.canfestival.profile = "DS-402".into();
    let text = project::to_toml(&od);
    assert!(text.starts_with("format = 3\n"));
    assert_eq!(project::from_toml(&text).unwrap(), od);
    let err = project::from_toml(&text.replace("DS-402", "DS-999")).unwrap_err();
    assert!(err.to_string().contains("unknown CanFestival profile"));

    od.canfestival.profile.clear();
    od.canfestival.ds302 = true;
    let text = project::to_toml(&od);
    assert!(text.starts_with("format = 3\n"));
    assert_eq!(project::from_toml(&text).unwrap(), od);
}

#[test]
fn srdo_round_trips_and_uses_format_three() {
    let mut od = common::sample_project();
    od.objects.get_mut(&0x2000).unwrap().subs[0].srdo = Srdo::Tx;
    let text = project::to_toml(&od);
    assert!(text.starts_with("format = 3\n"));
    assert!(text.contains("srdo = \"tx\""));
    assert_eq!(project::from_toml(&text).unwrap(), od);

    let plain = project::to_toml(&common::sample_project());
    assert!(plain.starts_with("format = 1\n"));
    assert!(!plain.contains("srdo ="));
}

#[test]
fn empty_export_setup_is_omitted() {
    let text = project::to_toml(&common::sample_project());
    assert!(!text.contains("\n[export]\n"));
}

#[test]
fn bad_export_stack_is_refused() {
    let err = project::from_toml("format = 1\n[export]\nstack = \"other\"\n")
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "unknown stack other (supported: co_stack, canopennode, canfestival)"
    );
}

#[test]
fn toml_escaping_survives_awkward_text() {
    let mut od = ObjectDictionary::new_default();
    let o = od.objects.get_mut(&0x1018).unwrap();
    o.description = "line \"one\"\nends with quote\"".into();
    o.subs[1].description = "back\\slash and \"\"\" triple\nsecond\tline".into();
    o.subs[1].name = "quote \" in name".into();
    let back = project::from_toml(&project::to_toml(&od)).unwrap();
    assert_eq!(od, back);
}

#[test]
fn value_problems_name_each_value_that_wont_export() {
    // The example exports as it is.
    assert_eq!(
        common::sample_project().value_problems(),
        Vec::<String>::new()
    );

    let mut od = common::sample_project();
    od.objects.get_mut(&0x1001).unwrap().subs[0].default = "300".into();
    let identity = od.objects.get_mut(&0x1018).unwrap();
    identity.subs[1].max = "lots".into();
    assert_eq!(
        od.value_problems(),
        [
            "0x1001: default 300 does not fit UNSIGNED8",
            "0x1018 sub 0x01: maximum \"lots\" is not a number",
        ]
    );

    // A default outside the limits, after the type problems of the same sub.
    let identity = od.objects.get_mut(&0x1018).unwrap();
    identity.subs[2].min = "0x100".into();
    identity.subs[2].default = "0x10".into();
    assert_eq!(
        od.value_problems()[2],
        "0x1018 sub 0x02: default 0x10 is below the minimum 0x100"
    );

    // Disabled objects are left out of exports, and so out of the check.
    od.objects.get_mut(&0x1018).unwrap().disabled = true;
    assert_eq!(
        od.value_problems(),
        ["0x1001: default 300 does not fit UNSIGNED8"]
    );
}

#[test]
fn format_key_is_checked() {
    let err = |format: &str| project::from_toml(format).unwrap_err().to_string();
    assert_eq!(
        err("format = 4"),
        format!(
            "project format 4 needs a newer Dictator; {} reads formats up to 3, so update it \
             (in CI, the GitHub Action's tag or `version` input, or `DICTATOR_VERSION` in the \
             GitLab example)",
            env!("CARGO_PKG_VERSION")
        )
    );
    assert_eq!(err("format = 0"), "unknown project format 0");
    assert_eq!(
        err("format = 1.0"),
        "project format must be a whole number, not 1.0"
    );
    assert_eq!(err("format = -1"), "unknown project format -1");
    assert_eq!(
        err("format = \"1\""),
        "project format must be a whole number, not \"1\""
    );
    assert_eq!(
        err(""),
        "not an object dictionary project (no `format` key)"
    );
}
