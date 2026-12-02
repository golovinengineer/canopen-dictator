// SPDX-License-Identifier: MIT OR Apache-2.0

//! CANopen object dictionary editor: core library (model, project file,
//! EDS import, EDS and Markdown export, and the editing session the front
//! ends share). XDD import and export are in `canopen-dictator-canopennode`,
//! the LGPL-licensed CanFestival C generator in `canopen-dictator-canfestival`,
//! and the GUI, terminal UI and command line in the `dictator` binary.

pub mod editor;
pub mod eds;
pub mod export;
pub mod model;
pub mod project;
