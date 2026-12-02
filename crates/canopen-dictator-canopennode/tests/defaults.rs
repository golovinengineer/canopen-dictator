// SPDX-License-Identifier: MIT OR Apache-2.0

use canopen_dictator_canopennode::defaults;
use canopen_dictator_core::model::{Object, ObjectDictionary, ObjectKind};

/// The mandatory objects, the emergency COB-ID, an RPDO with its mapping, a disabled TPDO, a
/// manufacturer object and the error history.
fn dictionary() -> ObjectDictionary {
    let mut od = ObjectDictionary::new_default();
    for (index, name) in [
        (0x1003, "Pre-defined error field"),
        (0x1014, "COB-ID EMCY"),
        (0x1017, "Producer heartbeat time"),
        (0x1401, "RPDO communication parameter"),
        (0x1601, "RPDO mapping parameter"),
        (0x1801, "TPDO communication parameter"),
        (0x2000, "Counter"),
    ] {
        od.objects.insert(index, Object::new(name, ObjectKind::Var));
    }
    od.objects.get_mut(&0x1801).unwrap().disabled = true;
    od
}

fn label_and_group(od: &ObjectDictionary, index: u16) -> (&str, &str) {
    let o = &od.objects[&index];
    (&o.count_label, &o.storage_group)
}

#[test]
fn apply_fills_in_empty_values_only_and_once() {
    let mut od = dictionary();
    let o = od.objects.get_mut(&0x1017).unwrap();
    o.count_label = "HEARTBEAT".into();
    o.storage_group = "PERSIST_APP".into();

    let changes = defaults::apply(&mut od);
    assert_eq!(
        changes,
        [
            "set count label NMT, storage group PERSIST_COMM on 0x1000 Device type",
            "set count label EM on 0x1001 Error register",
            "set count label EM_PROD, storage group PERSIST_COMM on 0x1014 COB-ID EMCY",
            "set storage group PERSIST_COMM on 0x1018 Identity",
            "set count label RPDO, storage group PERSIST_COMM on 0x1401 RPDO communication parameter",
            "set storage group PERSIST_COMM on 0x1601 RPDO mapping parameter",
            "set count label TPDO, storage group PERSIST_COMM on 0x1801 TPDO communication parameter",
        ]
    );
    assert_eq!(label_and_group(&od, 0x1017), ("HEARTBEAT", "PERSIST_APP"));
    assert_eq!(label_and_group(&od, 0x1003), ("", ""));
    assert_eq!(label_and_group(&od, 0x2000), ("", ""));

    let once = od.clone();
    assert!(defaults::apply(&mut od).is_empty());
    assert_eq!(od, once);
}

#[test]
fn check_warns_about_labels_that_change_the_stack_counts() {
    let mut od = dictionary();
    od.objects.get_mut(&0x1003).unwrap().count_label = "EM".into();
    od.objects.get_mut(&0x2000).unwrap().count_label = "DEMO".into();
    assert_eq!(
        defaults::check(&od),
        [
            "0x1000 Device type: no count label; CANopenNode expects NMT (fill in the \
             CANopenNode defaults: canopennode-defaults)",
            "0x1001 Error register: no count label; CANopenNode expects EM (fill in the \
             CANopenNode defaults: canopennode-defaults)",
            "0x1003 Pre-defined error field: count label EM; CANopenNode expects none",
            "0x1014 COB-ID EMCY: no count label; CANopenNode expects EM_PROD (fill in the \
             CANopenNode defaults: canopennode-defaults)",
            "0x1017 Producer heartbeat time: no count label; CANopenNode expects HB_PROD \
             (fill in the CANopenNode defaults: canopennode-defaults)",
            "0x1401 RPDO communication parameter: no count label; CANopenNode expects RPDO \
             (fill in the CANopenNode defaults: canopennode-defaults)",
            "no enabled object has count label NMT; CANopenNode's CANopen.c needs one (0x1000)",
            "no enabled object has count label EM_PROD; CANopenNode's CANopen.c needs one \
             (0x1014)",
            "no enabled object has count label HB_PROD; CANopenNode's CANopen.c needs one \
             (0x1017)",
        ]
    );

    defaults::apply(&mut od);
    od.objects.get_mut(&0x1017).unwrap().count_label = "HEARTBEAT".into();
    assert_eq!(
        defaults::check(&od),
        [
            "0x1003 Pre-defined error field: count label EM; CANopenNode expects none",
            "0x1017 Producer heartbeat time: count label HEARTBEAT; CANopenNode expects HB_PROD",
            "no enabled object has count label HB_PROD; CANopenNode's CANopen.c needs one \
             (0x1017)",
        ]
    );
    od.objects.get_mut(&0x1003).unwrap().count_label.clear();
    od.objects.get_mut(&0x1017).unwrap().count_label = "HB_PROD".into();
    assert!(defaults::check(&od).is_empty());
}
