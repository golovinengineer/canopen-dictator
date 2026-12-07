// SPDX-License-Identifier: MIT OR Apache-2.0

//! Remarks about an object that every front end shows next to it.

use canopen_dictator_canfestival::ds301;
use canopen_dictator_core::model::CfSettings;

/// Why edits to `index` may not show in the generated C: CanFestival
/// defines some communication objects, and those of the project's profiles,
/// itself. Empty for other indexes.
pub fn object_note(cf: &CfSettings, index: u16) -> String {
    match ds301::lookup(cf, index) {
        Some(t) => format!(
            "CanFestival defines this index itself as \"{}\": names, types and access rights in the generated C come from its {} table{}.",
            ds301::entry_name(t, index),
            match index {
                _ if ds301::find(index).is_some() => "DS-301",
                ..0x2000 => "DS-302",
                _ => &cf.profile,
            },
            if t.callback {
                ", and callbacks are always generated"
            } else {
                ""
            }
        ),
        None => String::new(),
    }
}
