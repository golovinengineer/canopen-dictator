// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use canopen_dictator_canopennode::xdd;
use canopen_dictator_core::model::*;
use canopen_dictator_core::project;

/// A file of the neutral example set (see `assets/example/README.md`).
fn asset(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/example")
        .join(name)
}

/// The example as imported from the CANopenEditor XDD.
fn sample_xdd() -> ObjectDictionary {
    xdd::load(&asset("example.xdd")).unwrap()
}

/// The checked-in project: the XDD plus CanFestival settings.
#[test]
fn xdd_import_reads_sample() {
    let od = sample_xdd();
    assert_eq!(od.device.vendor_name, "Example Vendor");
    assert_eq!(od.device.product_name, "Example Device");
    assert_eq!(od.device.baud_rates, vec![125, 250, 500, 1000]);
    assert_eq!((od.device.rpdo_count, od.device.tpdo_count), (4, 4));
    assert_eq!(od.device.created, "2026-01-01T15:00:00");

    let count = |k| od.objects.values().filter(|o| o.kind == k).count();
    assert_eq!(od.objects.len(), 63);
    assert_eq!(count(ObjectKind::Array), 6);
    assert_eq!(count(ObjectKind::Record), 23);
    let disabled: Vec<u16> = od
        .objects
        .iter()
        .filter(|(_, o)| o.disabled)
        .map(|(i, _)| *i)
        .collect();
    assert_eq!(disabled, [0x1013, 0x1029, 0x2FFF]);

    let o = &od.objects[&0x1000];
    assert_eq!(o.kind, ObjectKind::Var);
    assert_eq!(o.subs[0].data_type, DataType::U32);
    assert_eq!(o.subs[0].access, Access::Ro);
    assert_eq!(o.subs[0].default, "0x00000000");
    assert_eq!(o.storage_group, "PERSIST_COMM");
    assert_eq!(o.count_label, "NMT");

    // CANopenNode v4 PDO parameters have holes.
    let o = &od.objects[&0x1800];
    assert_eq!(o.sub(1).unwrap().default, "$NODEID+0x180");
    assert!(o.sub(4).is_none() && o.sub(6).is_some());
    assert!(od.objects[&0x1400].sub(3).is_none());

    // One VAR per data type and access kind.
    let var = |i: u16| &od.objects[&i].subs[0];
    let types: Vec<DataType> = (0x2000..=0x200E).map(|i| var(i).data_type).collect();
    use DataType::*;
    assert_eq!(
        types,
        [
            Boolean,
            I8,
            I16,
            I32,
            I64,
            U8,
            U16,
            U32,
            U64,
            Real32,
            Real64,
            VisibleString,
            OctetString,
            UnicodeString,
            Domain
        ]
    );
    assert_eq!(
        (var(0x2001).min.as_str(), var(0x2001).max.as_str()),
        ("-10", "10")
    );
    assert_eq!(var(0x2006).access, Access::Rww);
    assert_eq!(var(0x2007).access, Access::Rwr);
    assert_eq!(var(0x200F).access, Access::Const);
    assert_eq!(var(0x2010).access, Access::Wo);
    assert_eq!(var(0x2011).default, "$NODEID+0x100");
    assert_eq!(var(0x200C).default, "01 02 03 04");
    assert_eq!(var(0x2005).pdo, PdoMapping::Tpdo);
    assert_eq!(var(0x2000).pdo, PdoMapping::Rpdo);
    assert_eq!(var(0x2001).pdo, PdoMapping::Optional);

    let o = &od.objects[&0x2101];
    assert_eq!(o.kind, ObjectKind::Record);
    assert!(o.sub(4).is_none());
    assert_eq!(o.sub(6).unwrap().data_type, VisibleString);

    let o = &od.objects[&0x2102];
    assert_eq!(
        (o.storage_group.as_str(), o.count_label.as_str()),
        ("PERSIST_APP", "DEMO")
    );
    assert!(o.description.contains("<markup> & special"));
    assert!(o.sub(1).unwrap().description.contains("25 \u{b0}C"));

    // CANopenNode properties.
    assert!(od.device.lss_slave && !od.device.lss_master);
    assert_eq!(od.device.dummy_usage, [2, 3, 4, 5, 6, 7]);
    assert!(od.objects[&0x2005].flags_pdo && od.objects[&0x2101].flags_pdo);
    assert!(!od.objects[&0x2007].flags_pdo);
    assert_eq!(var(0x200B).string_length_min, 16);
    assert_eq!(od.objects[&0x2101].sub(6).unwrap().string_length_min, 12);

    // It exports as it is.
    assert_eq!(od.value_problems(), Vec::<String>::new());
}

#[test]
fn srdo_round_trips_for_var_and_record_sub() {
    let mut od = sample_xdd();
    od.objects.get_mut(&0x2000).unwrap().subs[0].srdo = Srdo::Tx;
    od.objects
        .get_mut(&0x2101)
        .unwrap()
        .subs
        .iter_mut()
        .find(|s| s.sub == 1)
        .unwrap()
        .srdo = Srdo::Trx;
    let text = assert_round_trip(&od, "srdo.xdd");
    assert!(text.contains("name=\"CO_accessSRDO\" value=\"tx\""));
}

#[test]
fn checked_in_sample_project_matches_xdd() {
    let mut from_xdd = sample_xdd();
    // The checked-in project adds the CanFestival settings made in
    // objdictedit for example.od; the XDD has no place for them.
    from_xdd.canfestival.node_name = "ExampleDevice".into();
    for i in [0x2000, 0x2006, 0x2101, 0x2102, 0x6200] {
        from_xdd.objects.get_mut(&i).unwrap().callback = true;
    }
    from_xdd.objects.get_mut(&0x2012).unwrap().subs[0].save = true;
    for s in from_xdd
        .objects
        .get_mut(&0x2102)
        .unwrap()
        .subs
        .iter_mut()
        .filter(|s| s.sub >= 1)
    {
        s.save = true;
    }
    assert_eq!(from_xdd, project::load(&asset("example.objdict")).unwrap());
}

/// XDD -> project -> XDD -> project gives the first project back, and the
/// second export is the first.
fn assert_round_trip(od: &ObjectDictionary, file_name: &str) -> String {
    let text = xdd::generate(od, file_name).unwrap();
    let again = xdd::parse(&text).unwrap();
    assert_eq!(&again, od);
    assert_eq!(xdd::generate(&again, file_name).unwrap(), text);
    text
}

/// The export is CANopenEditor's file line for line, except for the
/// generator comment, the creation time and modification date and time,
/// the device versions the project doesn't keep, the namespace order and
/// the final line break.
fn assert_like_canopeneditor(ours: &str, path: &str) {
    let theirs = std::fs::read_to_string(asset(path)).unwrap();
    let keep = |l: &&str| {
        ![
            "File is generated by",
            "versionType=",
            "<ISO15745ProfileContainer ",
        ]
        .iter()
        .any(|m| l.contains(m))
    };
    let mask = |l: &str| {
        let mut l = l.to_string();
        for a in [
            "fileCreationTime=\"",
            "fileModificationDate=\"",
            "fileModificationTime=\"",
        ] {
            if let Some(i) = l.find(a).map(|i| i + a.len()) {
                let end = i + l[i..].find('"').unwrap();
                l.replace_range(i..end, "");
            }
        }
        l
    };
    let a: Vec<String> = ours.lines().filter(keep).map(mask).collect();
    let b: Vec<String> = theirs.lines().filter(keep).map(mask).collect();
    if let Some(i) = a.iter().zip(&b).position(|(x, y)| x != y) {
        panic!("{path}: differs\n ours:   {:?}\n theirs: {:?}", a[i], b[i]);
    }
    assert_eq!(a.len(), b.len(), "{path}: line counts differ");
}

#[test]
fn xdd_export_round_trips_and_matches_canopeneditor() {
    let text = assert_round_trip(&sample_xdd(), "example.xdd");
    assert_like_canopeneditor(&text, "example.xdd");
    assert!(text.contains(
        "fileCreationDate=\"2026-01-01\" fileCreationTime=\"15:00:00\" fileModifiedBy=\"\" \
         fileModificationDate=\"2026-01-01\" fileModificationTime=\"15:00:00\""
    ));
}

#[test]
fn no_access_round_trips() {
    let mut od = sample_xdd();
    od.objects.get_mut(&0x2000).unwrap().subs[0].access = Access::No;
    let text = assert_round_trip(&od, "no-access.xdd");
    assert!(text.contains("access=\"noAccess\""), "{text}");
}

/// CANopenNode's own profile, with 22 disabled objects.
#[test]
fn canopennode_profile_round_trips() {
    let od = xdd::load(&asset("../canopennode/DS301_profile.xpd")).unwrap();
    let text = assert_round_trip(&od, "DS301_profile.xpd");
    // CANopenEditor 4.1 leaves the empty fileModifiedBy out of the second
    // ProfileBody; 4.2.3 (example.xdd) writes it.
    let (a, b) = text.rsplit_once(" fileModifiedBy=\"\"").unwrap();
    assert_like_canopeneditor(&format!("{a}{b}"), "../canopennode/DS301_profile.xpd");
}

/// Markup characters, line breaks and tabs in names and values; what the
/// examples don't have.
#[test]
fn xdd_export_round_trips_the_rest() {
    assert_round_trip(&ObjectDictionary::new_default(), "example.xdd");
    let mut od = sample_xdd();
    let o = od.objects.get_mut(&0x2000).unwrap();
    o.name = "a \"b\" <c> & d\te\nf".into();
    o.subs[0].name = o.name.clone();
    o.count_label = "\"&\"".into();
    o.subs[0].default = "x\ny".into();
    o.description = "a\r\nb\rc".into();
    o.subs[0].data_type = DataType::VisibleString;
    od.device.vendor_name = "A & B <c>".into();
    od.device.created_by = "\"me\"".into();
    (od.device.lss_slave, od.device.lss_master) = (false, true);
    od.objects.get_mut(&0x2001).unwrap().subs[0].max.clear();
    assert_round_trip(&od, "example.xdd");
}

/// Attributes in CANopenEditor's order (its re-export of example.xdd with
/// all four set).
#[test]
fn boot_up_flags_round_trip() {
    let mut od = sample_xdd();
    od.device.boot_up_slave = true;
    od.device.boot_up_master = true;
    od.device.lss_master = true;
    let text = assert_round_trip(&od, "example.xdd");
    assert!(text.contains(
        "<CANopenGeneralFeatures granularity=\"8\" nrOfRxPDO=\"4\" nrOfTxPDO=\"4\" \
         bootUpSlave=\"true\" layerSettingServiceSlave=\"true\" />\n        \
         <CANopenMasterFeatures bootUpMaster=\"true\" layerSettingServiceMaster=\"true\" />"
    ));
}

#[test]
fn odd_types_round_trip_as_bitstrings() {
    let mut od = sample_xdd();
    let u24 = &mut od.objects.get_mut(&0x2000).unwrap().subs[0];
    u24.data_type = DataType::U24;
    u24.default = "1193046".into();
    let i40 = &mut od.objects.get_mut(&0x2001).unwrap().subs[0];
    i40.data_type = DataType::I40;
    i40.default = "-1".into();
    let tod = &mut od.objects.get_mut(&0x2002).unwrap().subs[0];
    tod.data_type = DataType::TimeOfDay;
    tod.default.clear();
    let i56 = &mut od.objects.get_mut(&0x2101).unwrap().subs[1];
    i56.data_type = DataType::I56;
    i56.default = "-2".into();

    let text = assert_round_trip(&od, "example.xdd");
    assert!(text.contains("<BITSTRING />"), "{text}");
    assert!(
        text.contains("<q1:defaultValue value=\"56 34 12\" />"),
        "{text}"
    );
    assert!(
        text.contains("<q1:defaultValue value=\"FF FF FF FF FF\" />"),
        "{text}"
    );
    assert!(text.contains("dataType=\"0016\""), "{text}");
    assert!(text.contains("dataType=\"0014\""), "{text}");
}

/// Control characters XML 1.0 can't carry stop the export; a DOMAIN default
/// and an OCTET_STRING without one give warnings.
#[test]
fn xdd_export_refuses_control_characters_and_warns() {
    let mut od = sample_xdd();
    assert_eq!(xdd::warnings(&od), Vec::<String>::new());
    od.objects.get_mut(&0x2101).unwrap().subs[1].description = "a\u{1}b".into();
    assert_eq!(
        xdd::generate(&od, "example.xdd").unwrap_err().to_string(),
        "not exported: 0x2101 sub 0x01: description has U+0001, which an XDD can't carry"
    );
    let mut od = sample_xdd();
    od.device.vendor_name = "\u{ffff}".into();
    assert!(
        xdd::generate(&od, "example.xdd")
            .unwrap_err()
            .to_string()
            .contains("device: vendor name")
    );

    od.objects.get_mut(&0x200E).unwrap().subs[0].default = "01".into();
    od.objects.get_mut(&0x200C).unwrap().subs[0].default.clear();
    assert_eq!(
        xdd::warnings(&od),
        [
            "0x200C: an OCTET_STRING without a default reads back from the XDD as a DOMAIN",
            "0x200E: the XDD doesn't keep a DOMAIN's default"
        ]
    );

    let mut od = sample_xdd();
    od.objects.get_mut(&0x2100).unwrap().obj_flags = 1;
    assert_eq!(
        xdd::warnings(&od),
        ["0x2100: the XDD doesn't keep ObjFlags"]
    );
}
