// SPDX-License-Identifier: MIT OR Apache-2.0

//! The count labels CANopenNode needs on the standard objects, so that
//! `OD.h` has the `OD_CNT_*` macros `CANopen.c` checks, and the storage
//! groups its DS301 profile uses. Labels from CANopenNode's
//! `doc/objectDictionary.md`, storage groups from its
//! `example/DS301_profile.xpd` (`assets/canopennode/`), both at `9b8beed`.

use canopen_dictator_core::model::ObjectDictionary;

const PERSIST: &str = "PERSIST_COMM";

/// `(first index, last index, count label, storage group)`; an empty label
/// is none, an empty storage group is RAM.
const STANDARD: &[(u16, u16, &str, &str)] = &[
    (0x1000, 0x1000, "NMT", PERSIST),
    (0x1001, 0x1001, "EM", ""),
    (0x1005, 0x1005, "SYNC", PERSIST),
    (0x1006, 0x1006, "SYNC_PROD", PERSIST),
    (0x1007, 0x100A, "", PERSIST),
    (0x100C, 0x100D, "", PERSIST),
    (0x1010, 0x1010, "STORAGE", ""),
    (0x1012, 0x1012, "TIME", PERSIST),
    (0x1014, 0x1014, "EM_PROD", PERSIST),
    (0x1015, 0x1015, "", PERSIST),
    (0x1016, 0x1016, "HB_CONS", PERSIST),
    (0x1017, 0x1017, "HB_PROD", PERSIST),
    (0x1018, 0x1019, "", PERSIST),
    (0x1020, 0x1020, "", PERSIST),
    (0x1022, 0x1022, "", PERSIST),
    (0x1024, 0x1024, "", PERSIST),
    (0x1027, 0x1029, "", PERSIST),
    (0x1200, 0x1200, "SDO_SRV", ""),
    (0x1201, 0x127F, "SDO_SRV", PERSIST),
    (0x1280, 0x12FF, "SDO_CLI", PERSIST),
    (0x1300, 0x1300, "GFC", ""),
    (0x1301, 0x1340, "SRDO", ""),
    (0x1400, 0x15FF, "RPDO", PERSIST),
    (0x1600, 0x17FF, "", PERSIST),
    (0x1800, 0x19FF, "TPDO", PERSIST),
    (0x1A00, 0x1BFF, "", PERSIST),
];

/// The count label and storage group of a standard object.
fn standard(index: u16) -> (&'static str, &'static str) {
    STANDARD
        .iter()
        .find(|r| (r.0..=r.1).contains(&index))
        .map_or(("", ""), |r| (r.2, r.3))
}

/// Set the count label and storage group of every standard object,
/// disabled ones too, where they are empty; set values are kept. Returns
/// one line per object changed, such as `set count label NMT, storage group
/// PERSIST_COMM on 0x1000 Device type` (no colon: MSBuild reads a word like
/// "Error" before one as an error).
pub fn apply(od: &mut ObjectDictionary) -> Vec<String> {
    let mut changes = Vec::new();
    for (index, obj) in &mut od.objects {
        let (label, group) = standard(*index);
        let mut set = Vec::new();
        if obj.count_label.is_empty() && !label.is_empty() {
            obj.count_label = label.into();
            set.push(format!("count label {label}"));
        }
        if obj.storage_group.is_empty() && !group.is_empty() {
            obj.storage_group = group.into();
            set.push(format!("storage group {group}"));
        }
        if !set.is_empty() {
            changes.push(format!(
                "set {} on 0x{index:04X} {}",
                set.join(", "),
                obj.name
            ));
        }
    }
    changes
}

/// Count labels that differ from CANopenNode's `doc/objectDictionary.md`
/// table on enabled objects: a standard object without its label or with
/// another one, or any object with a standard object's label. Also the
/// labels its single-dictionary `CANopen.c` needs on exactly one object
/// (`#error` otherwise; `EM_PROD` with the default emergency producer)
/// when no enabled object has them.
pub fn check(od: &ObjectDictionary) -> Vec<String> {
    let mut warnings = Vec::new();
    for (index, obj) in od.enabled() {
        let (want, _) = standard(index);
        let have = obj.count_label.as_str();
        if have == want || (want.is_empty() && !STANDARD.iter().any(|r| r.2 == have)) {
            continue;
        }
        let at = format!("0x{index:04X} {}", obj.name);
        warnings.push(match (have, want) {
            ("", _) => format!(
                "{at}: no count label; CANopenNode expects {want} (fill in the CANopenNode \
                 defaults: canopennode-defaults)"
            ),
            (_, "") => format!("{at}: count label {have}; CANopenNode expects none"),
            _ => format!("{at}: count label {have}; CANopenNode expects {want}"),
        });
    }
    for &(index, _, label, _) in STANDARD {
        if ["NMT", "EM", "HB_PROD", "EM_PROD"].contains(&label)
            && !od.enabled().any(|(_, o)| o.count_label == label)
        {
            warnings.push(format!(
                "no enabled object has count label {label}; CANopenNode's CANopen.c needs \
                 one (0x{index:04X})"
            ));
        }
    }
    warnings
}
