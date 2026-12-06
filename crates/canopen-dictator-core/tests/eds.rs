// SPDX-License-Identifier: MIT OR Apache-2.0

mod common;

use canopen_dictator_core::export::eds;
use canopen_dictator_core::model::{Access, DataType, ObjectKind, PdoMapping};

/// Lines that legitimately differ: the sample was exported at a later time
/// than the project was created, and we keep no modification timestamp.
fn stable(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.starts_with("ModificationTime=") && !l.starts_with("ModificationDate="))
        .collect()
}

#[test]
fn eds_matches_canopeneditor_export() {
    let od = common::sample_project();
    let ours = eds::generate(&od, "example.eds").unwrap();
    let theirs = common::read_asset("example.eds");
    let (a, b) = (stable(&ours), stable(&theirs));
    for (n, (x, y)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(x, y, "first difference at filtered line {}", n + 1);
    }
    assert_eq!(a.len(), b.len());
}

#[test]
fn dcf_matches_canopeneditor_export_but_for_the_values() {
    let mut od = common::sample_project();
    od.canfestival.node_id = 5;
    let ours = eds::generate_dcf(&od, "example-cia.dcf").unwrap();
    // CANopenEditor leaves these empty or 0: the XDD has no configured values.
    let masked = |text: &str| -> Vec<String> {
        stable(text)
            .into_iter()
            .map(|l| match l.split_once('=') {
                Some((k, _))
                    if ["ParameterValue", "NodeID", "NodeName", "Baudrate"].contains(&k) =>
                {
                    format!("{k}=")
                }
                _ => l.to_string(),
            })
            .collect()
    };
    let (a, b) = (
        masked(&ours),
        masked(&common::read_asset("example-cia.dcf")),
    );
    for (n, (x, y)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(x, y, "first difference at filtered line {}", n + 1);
    }
    assert_eq!(a.len(), b.len());

    let after = |section: &str, key: &str| {
        let start = ours.find(&format!("\n[{section}]\n")).unwrap();
        let line = ours[start..].lines().find(|l| l.starts_with(key)).unwrap();
        line[key.len()..].to_string()
    };
    assert_eq!(after("DeviceComissioning", "NodeID="), "5");
    assert_eq!(after("DeviceComissioning", "NodeName="), "ExampleDevice");
    assert_eq!(after("DeviceComissioning", "Baudrate="), "125");
    assert_eq!(after("1800sub1", "ParameterValue="), "0x00000185");
    assert_eq!(after("1018sub1", "ParameterValue="), "0x00000000");
    assert_eq!(after("200D", "ParameterValue="), "");
    assert_eq!(after("1008", "ParameterValue="), "Example Device");

    // A result too big for the type keeps the formula.
    od.objects.get_mut(&0x2005).unwrap().subs[0].default = "$NODEID+0xFF".into();
    let ours = eds::generate_dcf(&od, "example-cia.dcf").unwrap();
    assert!(ours.contains("DefaultValue=$NODEID+0xFF\nParameterValue=$NODEID+0xFF\n"));
}

#[test]
fn no_access_object_is_left_out() {
    let mut od = common::sample_project();
    od.objects.get_mut(&0x2000).unwrap().subs[0].access = Access::No;
    let text = eds::generate(&od, "example.eds").unwrap();
    assert!(!text.contains("\n[2000]\n"));
    assert!(!text.contains("=0x2000"));
}

#[test]
fn eds_import_matches_project_and_exports_back() {
    let od = canopen_dictator_core::eds::load(&common::asset("example.eds")).unwrap();

    // What EDS has no place for (see the `eds` module doc), and the
    // CanFestival settings.
    let mut project = common::sample_project();
    project.canfestival = Default::default();
    project.objects.retain(|_, o| !o.disabled);
    for o in project.objects.values_mut() {
        o.description.clear();
        o.count_label.clear();
        o.flags_pdo &= o.kind == ObjectKind::Var;
        o.callback = false;
        for s in &mut o.subs {
            s.description.clear();
            s.string_length_min = 0;
            s.save = false;
            if s.pdo != PdoMapping::No {
                s.pdo = PdoMapping::Optional;
            }
        }
    }
    assert_eq!(od, project);

    let ours = eds::generate(&od, "example.eds").unwrap();
    let theirs = common::read_asset("example.eds");
    assert_eq!(stable(&ours), stable(&theirs));
}

#[test]
fn odd_types_round_trip() {
    let text = "[ManufacturerObjects]\nSupportedObjects=2\n1=0x2100\n2=0x2101\n\
        [2100]\nParameterName=Unsigned40\nObjectType=0x7\nDataType=0x0018\n\
        AccessType=rw\nDefaultValue=0xFFFFFFFFFF\n\
        [2101]\nParameterName=Time\nObjectType=0x7\nDataType=0x000C\n\
        AccessType=ro\nDefaultValue=123\n";
    let od = canopen_dictator_core::eds::parse(text).unwrap();
    assert_eq!(od.objects[&0x2100].subs[0].data_type, DataType::U40);
    assert_eq!(od.objects[&0x2101].subs[0].data_type, DataType::TimeOfDay);
    let exported = eds::generate(&od, "odd.eds").unwrap();
    assert!(exported.contains("DataType=0x0018"), "{exported}");
    assert!(exported.contains("DataType=0x000C"), "{exported}");
    let back = canopen_dictator_core::eds::parse(&exported).unwrap();
    assert_eq!(back.objects[&0x2100].subs[0].data_type, DataType::U40);
    assert_eq!(back.objects[&0x2101].subs[0].data_type, DataType::TimeOfDay);
}

#[test]
fn boot_up_flags_and_obj_flags_round_trip() {
    let theirs = common::read_asset("example.eds")
        .replace("SimpleBootUpMaster=0", "SimpleBootUpMaster=1")
        .replace("SimpleBootUpSlave=0", "SimpleBootUpSlave=1")
        .replace(";TPDODetectCos=1\n", ";TPDODetectCos=1\nObjFlags=3\n")
        .replace("SubNumber=0x9\n", "SubNumber=0x9\nObjFlags=1\n");
    let od = canopen_dictator_core::eds::parse(&theirs).unwrap();
    assert!(od.device.boot_up_master && od.device.boot_up_slave);
    assert_eq!(od.objects[&0x2005].obj_flags, 3);
    assert_eq!(od.objects[&0x2100].obj_flags, 1);
    let ours = eds::generate(&od, "example.eds").unwrap();
    assert_eq!(stable(&ours), stable(&theirs));
}

#[test]
fn compact_array_is_expanded() {
    let od = canopen_dictator_core::eds::parse(
        "[ManufacturerObjects]\nSupportedObjects=2\n1=0x2100\n2=0x2102\n\
         [2100]\nParameterName=Demo array\nObjectType=0x8\nCompactSubObj=3\n\
         DataType=0x0003\nAccessType=rw\nLowLimit=-5\nHighLimit=100\nDefaultValue=7\n\
         PDOMapping=1\n\
         [2102]\nParameterName=Named\nObjectType=0x8\nCompactSubObj=2\nDataType=0x0007\n\
         AccessType=ro\nDefaultValue=5\n\
         [2102Name]\nNrOfEntries=1\n2=Second\n\
         [2102Value]\nNrOfEntries=1\n1=0x42\n",
    )
    .unwrap();
    let a = &od.objects[&0x2100];
    let subs: Vec<_> = a
        .subs
        .iter()
        .map(|s| (s.name.as_str(), s.data_type, s.access, s.default.as_str()))
        .collect();
    assert_eq!(
        subs,
        [
            ("NrOfObjects", DataType::U8, Access::Ro, "0x03"),
            ("Demo array01", DataType::I16, Access::Rw, "7"),
            ("Demo array02", DataType::I16, Access::Rw, "7"),
            ("Demo array03", DataType::I16, Access::Rw, "7"),
        ]
    );
    let s = &a.subs[3];
    assert_eq!(
        (s.min.as_str(), s.max.as_str(), s.pdo),
        ("-5", "100", PdoMapping::Optional)
    );
    let n = &od.objects[&0x2102];
    let subs: Vec<_> = n
        .subs
        .iter()
        .map(|s| (s.name.as_str(), s.default.as_str()))
        .collect();
    assert_eq!(
        subs,
        [
            ("NrOfObjects", "0x02"),
            ("Named01", "0x42"),
            ("Second", "5")
        ]
    );
}
