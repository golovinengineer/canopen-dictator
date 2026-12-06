// SPDX-License-Identifier: LGPL-2.1-or-later
// Part of the Rust port of CanFestival objdictgen; see lib.rs for copyright.

#![allow(dead_code)]
use std::path::PathBuf;

use canopen_dictator_canfestival::gen_c::NONSTRING_DEFINE;
use canopen_dictator_core::model::ObjectDictionary;
use canopen_dictator_core::project;

/// A file of the neutral example set (see `assets/example/README.md`).
pub fn asset(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/example")
        .join(name)
}

pub fn read_asset(name: &str) -> String {
    std::fs::read_to_string(asset(name)).unwrap()
}

/// The checked-in project as the CanFestival references were made from it:
/// CanFestival settings included, and the two objects CanFestival cannot
/// take left out (UNICODE_STRING 0x200D; DOMAIN 0x200E has no initial
/// value, which gen_cfile refuses).
pub fn canfestival_project() -> ObjectDictionary {
    let mut od = project::load(&asset("example.objdict")).unwrap();
    for i in [0x200D, 0x200E] {
        od.objects.get_mut(&i).unwrap().disabled = true;
    }
    od
}

/// Give callback tables named without the node name (`Demo_boolean_callbacks`) the node name.
pub fn prefix_callbacks(text: &str) -> String {
    let mut prefixed = String::new();
    for (i, piece) in text.split(' ').enumerate() {
        if i > 0 {
            prefixed.push(' ');
        }
        let ident = piece.trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        if ident.ends_with("_callbacks") && !ident.starts_with("ExampleDevice_") {
            prefixed.push_str("ExampleDevice_");
        }
        prefixed.push_str(piece);
    }
    prefixed
}

/// Compare generated C with raw gen_cfile output. Only the token stream is
/// comparable (formatting differs). The reference's header comment, which
/// names gen_cfile, is swapped for Dictator's, and five gen_cfile bugs that
/// Dictator deliberately does not copy are undone in it: `0x-64` for a
/// negative number (not valid C), a doubled `const CONSTSTORE`, a mapped
/// object's callback table named without the node name (`Demo_boolean_callbacks`),
/// a co_stack entry typed `valueRange_1` (the define is
/// `ExampleDevice_valueRange_1`) and REAL defaults of value-range typed
/// entries truncated to hex (1.5 as `0x1`).
/// Dictator's `DICTATOR_NONSTRING`, its definition and its uses on string and
/// domain arrays, is taken out of ours.
pub fn assert_same_tokens(ours: &str, theirs: &str, what: &str) {
    let squash = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let ours = ours
        .replace(NONSTRING_DEFINE, "")
        .replace("DICTATOR_NONSTRING ", "");
    let theirs = squash(&prefix_callbacks(theirs))
        .replace(
            "/*Filegeneratedbygen_cfile.py.Shouldnotbemodified.*/",
            "/*GeneratedbyDictator.Donotedit.*/",
        )
        .replace("0x-", "-0x")
        .replace("constCONSTSTOREconstCONSTSTORE", "constCONSTSTORE")
        .replace(",valueRange_", ",ExampleDevice_valueRange_")
        .replace("ExampleDevice_valueRange_EMC", "valueRange_EMC")
        .replace("Demo_real32=0x1;", "Demo_real32=1.500000;")
        .replace(
            "Demo_parameters_Ratio=0x0;",
            "Demo_parameters_Ratio=0.750000;",
        );
    let (a, b): (Vec<char>, Vec<char>) =
        (squash(&ours).chars().collect(), theirs.chars().collect());
    if a == b {
        return;
    }
    let at = a
        .iter()
        .zip(&b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    let ctx = |v: &[char]| -> String {
        v[at.saturating_sub(120)..(at + 120).min(v.len())]
            .iter()
            .collect()
    };
    panic!(
        "{what} differs at squashed offset {at}\n ours:   {}\n theirs: {}",
        ctx(&a),
        ctx(&b)
    );
}
