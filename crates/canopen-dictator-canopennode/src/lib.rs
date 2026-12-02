// SPDX-License-Identifier: MIT OR Apache-2.0

//! CANopen object dictionary editor: CANopenNode and CANopenEditor formats
//! (XDD import and export, CANopenNode v4 `OD.c` / `OD.h`, CANopenNode's
//! standard count labels and storage groups). The model and project file are
//! in `canopen-dictator-core`.

pub mod defaults;
pub mod gen_c;
pub mod xdd;
