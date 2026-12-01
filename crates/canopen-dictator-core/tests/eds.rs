// SPDX-License-Identifier: MIT OR Apache-2.0

mod common;

use canopen_dictator_core::export::eds;
use canopen_dictator_core::model::{ObjectKind, PdoMapping};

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
    let ours = eds::generate(&od, "example.eds");
    let theirs = common::read_asset("example.eds");
    let (a, b) = (stable(&ours), stable(&theirs));
    for (n, (x, y)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(x, y, "first difference at filtered line {}", n + 1);
    }
    assert_eq!(a.len(), b.len());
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

    let ours = eds::generate(&od, "example.eds");
    let theirs = common::read_asset("example.eds");
    assert_eq!(stable(&ours), stable(&theirs));
}
