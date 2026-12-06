// SPDX-License-Identifier: MIT OR Apache-2.0

//! CANopenNode v4 object dictionary: `OD.c` / `OD.h`, in the form
//! CANopenEditor's v4 exporter writes them, so the files can replace its
//! output. Written from CANopenNode's documentation (`doc/objectDictionary.md`,
//! `301/CO_ODinterface.h`) and from files CANopenEditor generated, not from
//! CANopenEditor's source.
//!
//! Every C name that belongs to the dictionary starts with its name (`OD`
//! by default: `OD_RAM`, `OD_ENTRY_H1000`, `OD_CNT_RPDO`), so several
//! dictionaries can be linked into one program (`CO_MULTIPLE_OD`).
//!
//! A sub-object without a default holds no data in the dictionary (the
//! application supplies it through an OD extension): it gets no variable
//! and a `NULL` pointer. So does every DOMAIN, and a string with no default
//! and no `CO_stringLengthMin`.

use std::fmt::Write as _;

use anyhow::{Context, Result, anyhow, bail};

use canopen_dictator_core::model::*;

/// The dictionary name when there is only one.
pub const DEFAULT_NAME: &str = "OD";

/// `CO_config_t` members that `<name>_INIT_CONFIG` sets, in `CO_config_t`'s
/// order: `CNT_<label>` from the count label, `CNT_ARR_<index>` from an
/// ARRAY, `ENTRY_H<index>` from an object; 0 or `NULL` when there is none.
/// `ENTRY_H100C`/`ENTRY_H100D` are set only when the object exists, since
/// CANopenNode 4.0 lacks them.
const CONFIG: [&str; 42] = [
    "CNT_NMT",
    "ENTRY_H1017",
    "CNT_HB_CONS",
    "CNT_ARR_1016",
    "ENTRY_H1016",
    "ENTRY_H100C",
    "ENTRY_H100D",
    "CNT_EM",
    "ENTRY_H1001",
    "ENTRY_H1014",
    "ENTRY_H1015",
    "CNT_ARR_1003",
    "ENTRY_H1003",
    "CNT_SDO_SRV",
    "ENTRY_H1200",
    "CNT_SDO_CLI",
    "ENTRY_H1280",
    "CNT_TIME",
    "ENTRY_H1012",
    "CNT_SYNC",
    "ENTRY_H1005",
    "ENTRY_H1006",
    "ENTRY_H1007",
    "ENTRY_H1019",
    "CNT_RPDO",
    "ENTRY_H1400",
    "ENTRY_H1600",
    "CNT_TPDO",
    "ENTRY_H1800",
    "ENTRY_H1A00",
    "CNT_LEDS",
    "CNT_GFC",
    "ENTRY_H1300",
    "CNT_SRDO",
    "ENTRY_H1301",
    "ENTRY_H1381",
    "ENTRY_H13FE",
    "ENTRY_H13FF",
    "CNT_LSS_SLV",
    "CNT_LSS_MST",
    "CNT_GTWA",
    "CNT_TRACE",
];

/// What one sub-object puts into the C files.
struct Var {
    /// C member name in a RECORD's structure.
    name: String,
    /// C type of the value, or of one element of a string.
    c_type: &'static str,
    /// Element count of a string (`char name[6]`); `None` for numbers.
    len: Option<usize>,
    /// Initializer; `None` when the dictionary holds no data for it.
    init: Option<String>,
    /// `dataLength`: bytes, without a string's terminating zero.
    data_length: usize,
    attribute: String,
}

struct Entry<'a> {
    index: u16,
    obj: &'a Object,
    /// `deviceType` from "Device type".
    name: String,
    /// Variable name, `x1000_deviceType`.
    x: String,
    /// Object name, `o_1000_deviceType`.
    o: String,
    vars: Vec<Var>,
}

impl Entry<'_> {
    fn group(&self) -> &str {
        match self.obj.storage_group.as_str() {
            "" => "RAM",
            g => g,
        }
    }

    fn has_data(&self) -> bool {
        self.vars.iter().any(|v| v.init.is_some())
    }
}

/// CANopenEditor's C name of an object or sub-object: words joined in
/// camel case, `-` as `_`, other characters dropped; a first word in
/// capitals keeps them, and `_` keeps two of them apart ("COB-ID SYNC
/// message" -> `COB_ID_SYNCMessage`).
fn c_name(name: &str) -> String {
    let mut out = String::new();
    for (i, word) in name.split_whitespace().enumerate() {
        let word: String = word
            .chars()
            .filter_map(|c| match c {
                '-' => Some('_'),
                c if c.is_ascii_alphanumeric() || c == '_' => Some(c),
                _ => None,
            })
            .collect();
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            if first.is_ascii_uppercase() && out.ends_with(|c: char| c.is_ascii_uppercase()) {
                out.push('_');
            }
            if i == 0 && word.chars().any(|c| c.is_ascii_lowercase()) {
                out.push(first.to_ascii_lowercase());
            } else {
                out.push(first.to_ascii_uppercase());
            }
            out.extend(chars);
        }
    }
    out
}

/// A default as an integer: `$NODEID` counts as 0, CANopenNode adds the
/// node-ID at run time.
fn int_value(text: &str) -> Option<i128> {
    let upper = text.to_ascii_uppercase();
    match upper.as_str() {
        "TRUE" => Some(1),
        "FALSE" => Some(0),
        _ => match upper.strip_prefix("$NODEID") {
            Some(rest) => match rest.trim().strip_prefix('+') {
                Some(offset) => parse_int(offset),
                None => rest.trim().is_empty().then_some(0),
            },
            None => parse_int(text),
        },
    }
}

fn var(s: &SubObject) -> Result<Var> {
    use DataType::*;
    let text = s.default.trim();
    let (c_type, size) = match s.data_type {
        Boolean => ("bool_t", 1),
        I8 => ("int8_t", 1),
        I16 => ("int16_t", 2),
        I32 => ("int32_t", 4),
        I64 => ("int64_t", 8),
        U8 => ("uint8_t", 1),
        U16 => ("uint16_t", 2),
        U32 => ("uint32_t", 4),
        U64 => ("uint64_t", 8),
        Real32 => ("float32_t", 4),
        Real64 => ("float64_t", 8),
        VisibleString => ("char", 1),
        OctetString => ("uint8_t", 1),
        UnicodeString => ("uint16_t", 2),
        Domain => ("", 0),
        I24 | U24 => ("uint8_t", 3),
        I40 | U40 => ("uint8_t", 5),
        I48 | U48 | TimeOfDay | TimeDifference => ("uint8_t", 6),
        I56 | U56 => ("uint8_t", 7),
    };
    let elements =
        |items: Vec<String>| (!items.is_empty()).then(|| format!("{{{}}}", items.join(", ")));
    let (len, init, data_length) = match s.data_type {
        Domain => (None, None, 0),
        VisibleString | UnicodeString => {
            let units: Vec<u16> = if s.data_type == VisibleString {
                text.bytes().map(u16::from).collect()
            } else {
                text.encode_utf16().collect()
            };
            let n = units.len().max(s.string_length_min as usize);
            let unit = |u: u16| match (s.data_type, u) {
                (UnicodeString, u) => format!("0x{u:04X}"),
                (_, 0) => "0".to_string(),
                (_, 0x27 | 0x5C) => format!("'\\{}'", u as u8 as char),
                (_, 0x20..=0x7E) => format!("'{}'", u as u8 as char),
                (_, u) => format!("'\\x{u:02X}'"),
            };
            let items = (n > 0).then(|| {
                (0..=n)
                    .map(|i| unit(units.get(i).copied().unwrap_or(0)))
                    .collect()
            });
            (Some(n + 1), items.and_then(elements), n * size)
        }
        OctetString => {
            let hex: String = text.split_whitespace().collect();
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| {
                    hex.get(i..i + 2)
                        .and_then(|b| u8::from_str_radix(b, 16).ok())
                })
                .collect::<Option<Vec<u8>>>()
                .ok_or_else(|| anyhow!("default {text:?} is not hex bytes"))?;
            let n = bytes.len();
            (
                Some(n),
                elements(bytes.iter().map(|b| format!("0x{b:02X}")).collect()),
                n,
            )
        }
        I24 | I40 | I48 | I56 | U24 | U40 | U48 | U56 | TimeOfDay | TimeDifference => {
            if text.is_empty() {
                (Some(size), None, size)
            } else {
                let v =
                    int_value(text).ok_or_else(|| anyhow!("default {text:?} is not a number"))?;
                let bytes = (0..size).map(|i| format!("0x{:02X}", (v >> (i * 8)) as u8));
                (Some(size), elements(bytes.collect()), size)
            }
        }
        _ if text.is_empty() => (None, None, size),
        Real32 | Real64 => (None, Some(text.to_string()), size),
        t => {
            let v = int_value(text).ok_or_else(|| anyhow!("default {text:?} is not a number"))?;
            let init = match t {
                Boolean => (if v != 0 { "true" } else { "false" }).to_string(),
                // The literal 9223372036854775808 has no signed type.
                I64 if v == i64::MIN.into() => "(-9223372036854775807 - 1)".to_string(),
                I8 | I16 | I32 | I64 => v.to_string(),
                _ => format!("0x{v:0w$X}", w = size * 2),
            };
            (None, Some(init), size)
        }
    };
    let mut attribute = match s.access {
        Access::Ro | Access::Const => vec!["ODA_SDO_R"],
        Access::Wo => vec!["ODA_SDO_W"],
        Access::Rw | Access::Rwr | Access::Rww => vec!["ODA_SDO_RW"],
        Access::No => Vec::new(),
    };
    match s.pdo {
        PdoMapping::Tpdo => attribute.push("ODA_TPDO"),
        PdoMapping::Rpdo => attribute.push("ODA_RPDO"),
        PdoMapping::Optional => attribute.push("ODA_TRPDO"),
        PdoMapping::No => {}
    }
    match s.srdo {
        Srdo::Tx => attribute.push("ODA_TSRDO"),
        Srdo::Rx => attribute.push("ODA_RSRDO"),
        Srdo::Trx => attribute.push("ODA_TRSRDO"),
        Srdo::No => {}
    }
    if len.is_none() && size > 1 {
        attribute.push("ODA_MB");
    }
    if matches!(s.data_type, VisibleString | UnicodeString) {
        attribute.push("ODA_STR");
    }
    Ok(Var {
        name: c_name(&s.name),
        c_type,
        len,
        init,
        data_length,
        attribute: if attribute.is_empty() {
            "0".into()
        } else {
            attribute.join(" | ")
        },
    })
}

const STARS: &str =
    "*******************************************************************************";

fn banner(title: &str) -> String {
    format!("/{STARS}\n    {title}\n{STARS}/\n")
}

fn dims(v: &Var) -> String {
    v.len.map(|n| format!("[{n}]")).unwrap_or_default()
}

/// Generated sources `(c_file, header_file)` for the dictionary named `p`
/// ([`DEFAULT_NAME`] for a single one), with the header included as `header_name`.
pub fn generate(od: &ObjectDictionary, p: &str, header_name: &str) -> Result<(String, String)> {
    if !is_c_identifier(p) {
        bail!(
            "The CANopenNode object dictionary name {p:?} prefixes the generated C names, \
             so it must be a C identifier: ASCII letters, digits and `_`, not starting with \
             a digit, and not a C keyword. Set it with `--prefix`; the default is \
             {DEFAULT_NAME}."
        );
    }
    let mut entries = Vec::new();
    for (index, obj) in od.enabled() {
        let at = || format!("0x{index:04X} {}", obj.name);
        for (what, v) in [
            ("storage group", &obj.storage_group),
            ("count label", &obj.count_label),
        ] {
            if !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                bail!(
                    "{}: the CANopenNode {what} {v:?} becomes part of C names, so it may \
                     have only ASCII letters, digits and `_`",
                    at()
                );
            }
        }
        let vars = obj
            .subs
            .iter()
            .map(|s| var(s).with_context(|| format!("{} sub 0x{:02X}", at(), s.sub)))
            .collect::<Result<Vec<_>>>()?;
        // A scalar element: no C array (strings, odd-size integers) and not a DOMAIN.
        if obj.kind == ObjectKind::Array
            && !vars
                .get(1)
                .is_some_and(|v| v.len.is_none() && !v.c_type.is_empty())
        {
            bail!(
                "{}: the CANopenNode export takes ARRAYs of numbers with at least one \
                 element; make it a RECORD or disable it (untick Enabled, or \
                 `disabled = true` in the project file)",
                at()
            );
        }
        if obj.kind == ObjectKind::Record {
            for (i, (s, v)) in obj.subs.iter().zip(&vars).enumerate() {
                if !is_c_identifier(&v.name) || vars[..i].iter().any(|w| w.name == v.name) {
                    bail!(
                        "{} sub 0x{:02X}: its name gives the C member name {:?}, which is \
                         not a C identifier or repeats an earlier sub-object's; rename the \
                         sub-object",
                        at(),
                        s.sub,
                        v.name
                    );
                }
            }
        }
        let name = c_name(&obj.name);
        entries.push(Entry {
            index,
            obj,
            x: format!("x{index:04X}_{name}"),
            o: format!("o_{index:04X}_{name}"),
            name,
            vars,
        });
    }

    let mut counts: Vec<(&str, usize)> = Vec::new();
    let mut groups: Vec<&str> = Vec::new();
    for e in &entries {
        let label = e.obj.count_label.as_str();
        if !label.is_empty() {
            match counts.iter_mut().find(|(l, _)| *l == label) {
                Some((_, n)) => *n += 1,
                None => counts.push((label, 1)),
            }
        }
        if e.has_data() && !groups.contains(&e.group()) {
            groups.push(e.group());
        }
    }
    let arrays = || entries.iter().filter(|e| e.obj.kind == ObjectKind::Array);
    // An ARRAY's elements hold data if any of them has a default.
    let array_data = |e: &Entry| e.vars[1..].iter().any(|v| v.init.is_some());

    let d = &od.device;
    let header = format!(
        "/{STARS}\n    CANopen Object Dictionary definition for CANopenNode V4\n\n    \
         Generated by Dictator. Do not edit.\n"
    );
    let info = format!(
        "\n    File info:\n        File Version: {}\n        Created:      {}\n        \
         Created By:   {}\n        Modified:     {}\n\n    Device Info:\n        \
         Vendor Name:  {}\n        Vendor ID:    {}\n        Product Name: {}\n        \
         Product ID:   {}\n\n        Description:  {}\n",
        d.file_version,
        d.created,
        d.created_by,
        d.created,
        d.vendor_name,
        d.vendor_id,
        d.product_name,
        d.product_id,
        d.description
    )
    .replace("*/", "* /");
    let end = format!("{STARS}/\n");

    // --- OD.h -----------------------------------------------------------
    let mut h = format!("{header}{info}{end}\n#ifndef {p}_H\n#define {p}_H\n");
    h += &banner("Counters of OD objects");
    for (label, n) in &counts {
        let _ = writeln!(h, "#define {p}_CNT_{label} {n}");
    }
    h += "\n\n";
    h += &banner("Sizes of OD arrays");
    for e in arrays() {
        let _ = writeln!(
            h,
            "#define {p}_CNT_ARR_{:04X} {}",
            e.index,
            e.vars.len() - 1
        );
    }
    h += "\n\n";
    h += &banner("OD data declaration of all groups");
    for g in &groups {
        h += "typedef struct {\n";
        for e in entries.iter().filter(|e| e.has_data() && e.group() == *g) {
            let x = &e.x;
            match e.obj.kind {
                ObjectKind::Var => {
                    let v = &e.vars[0];
                    let _ = writeln!(h, "    {} {x}{};", v.c_type, dims(v));
                }
                ObjectKind::Array => {
                    if e.vars[0].init.is_some() {
                        let _ = writeln!(h, "    {} {x}_sub0;", e.vars[0].c_type);
                    }
                    if array_data(e) {
                        let _ = writeln!(
                            h,
                            "    {} {x}[{p}_CNT_ARR_{:04X}];",
                            e.vars[1].c_type, e.index
                        );
                    }
                }
                ObjectKind::Record => {
                    h += "    struct {\n";
                    for v in e.vars.iter().filter(|v| v.init.is_some()) {
                        let _ = writeln!(h, "        {} {}{};", v.c_type, v.name, dims(v));
                    }
                    let _ = writeln!(h, "    }} {x};");
                }
            }
        }
        let _ = writeln!(h, "}} {p}_{g}_t;\n");
    }
    for g in &groups {
        let _ = writeln!(
            h,
            "#ifndef {p}_ATTR_{g}\n#define {p}_ATTR_{g}\n#endif\n\
             extern {p}_ATTR_{g} {p}_{g}_t {p}_{g};\n"
        );
    }
    let _ = writeln!(
        h,
        "#ifndef {p}_ATTR_OD\n#define {p}_ATTR_OD\n#endif\nextern {p}_ATTR_OD OD_t *{p};\n\n"
    );
    h += &banner("Object dictionary entries - shortcuts");
    for (i, e) in entries.iter().enumerate() {
        let _ = writeln!(h, "#define {p}_ENTRY_H{:04X} &{p}->list[{i}]", e.index);
    }
    h += "\n\n";
    h += &banner("Object dictionary entries - shortcuts with names");
    for (i, e) in entries.iter().enumerate() {
        let _ = writeln!(
            h,
            "#define {p}_ENTRY_H{:04X}_{} &{p}->list[{i}]",
            e.index, e.name
        );
    }
    h += "\n\n";
    h += &banner("OD config structure");
    let _ = writeln!(
        h,
        "#ifdef CO_MULTIPLE_OD\n#define {p}_INIT_CONFIG(config) {{\\"
    );
    for field in CONFIG {
        let index = |hex: &str| u16::from_str_radix(hex, 16).ok();
        let (defined, none) = if let Some(i) = field.strip_prefix("ENTRY_H").and_then(index) {
            let defined = entries.iter().any(|e| e.index == i);
            if !defined && matches!(i, 0x100C | 0x100D) {
                continue;
            }
            (defined, "NULL")
        } else if let Some(i) = field.strip_prefix("CNT_ARR_").and_then(index) {
            (arrays().any(|e| e.index == i), "0")
        } else {
            let label = &field["CNT_".len()..];
            (counts.iter().any(|(l, _)| *l == label), "0")
        };
        let _ = if defined {
            writeln!(h, "    (config).{field} = {p}_{field};\\")
        } else {
            writeln!(h, "    (config).{field} = {none};\\")
        };
    }
    let _ = writeln!(h, "}}\n#endif\n\n#endif /* {p}_H */");

    // --- OD.c -----------------------------------------------------------
    let mut c = format!(
        "{header}{end}\n#define OD_DEFINITION\n#include \"301/CO_ODinterface.h\"\n\
         #include \"{header_name}\"\n\n#if CO_VERSION_MAJOR < 4\n\
         #error This Object dictionary is compatible with CANopenNode V4.0 and above!\n\
         #endif\n\n"
    );
    c += &banner("OD data initialization of all groups");
    for g in &groups {
        let mut items = Vec::new();
        for e in entries.iter().filter(|e| e.has_data() && e.group() == *g) {
            let x = &e.x;
            match e.obj.kind {
                ObjectKind::Var => {
                    items.push(format!(
                        "    .{x} = {}",
                        e.vars[0].init.as_deref().unwrap_or("")
                    ));
                }
                ObjectKind::Array => {
                    if let Some(init) = &e.vars[0].init {
                        items.push(format!("    .{x}_sub0 = {init}"));
                    }
                    if array_data(e) {
                        let values: Vec<&str> = e.vars[1..]
                            .iter()
                            .map(|v| v.init.as_deref().unwrap_or("0"))
                            .collect();
                        items.push(format!("    .{x} = {{{}}}", values.join(", ")));
                    }
                }
                ObjectKind::Record => {
                    let members: Vec<String> = e
                        .vars
                        .iter()
                        .filter_map(|v| Some(format!("        .{} = {}", v.name, v.init.as_ref()?)))
                        .collect();
                    items.push(format!("    .{x} = {{\n{}\n    }}", members.join(",\n")));
                }
            }
        }
        let _ = writeln!(
            c,
            "{p}_ATTR_{g} {p}_{g}_t {p}_{g} = {{\n{}\n}};\n",
            items.join(",\n")
        );
    }
    c += "\n\n";
    c += &banner("All OD objects (constant definitions)");
    c += "typedef struct {\n";
    for e in &entries {
        let o = &e.o;
        let _ = match e.obj.kind {
            ObjectKind::Var => writeln!(c, "    OD_obj_var_t {o};"),
            ObjectKind::Array => writeln!(c, "    OD_obj_array_t {o};"),
            ObjectKind::Record => writeln!(c, "    OD_obj_record_t {o}[{}];", e.vars.len()),
        };
    }
    let _ = writeln!(
        c,
        "}} {p}Objs_t;\n\nstatic CO_PROGMEM {p}Objs_t {p}Objs = {{"
    );
    let mut objs = Vec::new();
    for e in &entries {
        let x = format!("&{p}_{}.{}", e.group(), e.x);
        let ptr = |v: &Var, member: String| match v.init {
            Some(_) => format!("{member}{}", if v.len.is_some() { "[0]" } else { "" }),
            None => "NULL".into(),
        };
        let body = match e.obj.kind {
            ObjectKind::Var => {
                let v = &e.vars[0];
                format!(
                    "        .dataOrig = {},\n        .attribute = {},\n        .dataLength = {}",
                    ptr(v, x.clone()),
                    v.attribute,
                    v.data_length
                )
            }
            ObjectKind::Array => {
                let (v0, v) = (&e.vars[0], &e.vars[1]);
                format!(
                    "        .dataOrig0 = {},\n        .dataOrig = {},\n        \
                     .attribute0 = {},\n        .attribute = {},\n        \
                     .dataElementLength = {},\n        .dataElementSizeof = sizeof({})",
                    ptr(v0, format!("{x}_sub0")),
                    if array_data(e) { format!("{x}[0]") } else { "NULL".into() },
                    v0.attribute,
                    v.attribute,
                    v.data_length,
                    v.c_type
                )
            }
            ObjectKind::Record => e
                .obj
                .subs
                .iter()
                .zip(&e.vars)
                .map(|(s, v)| {
                    format!(
                        "        {{\n            .dataOrig = {},\n            .subIndex = {},\n            \
                         .attribute = {},\n            .dataLength = {}\n        }}",
                        ptr(v, format!("{x}.{}", v.name)),
                        s.sub,
                        v.attribute,
                        v.data_length
                    )
                })
                .collect::<Vec<_>>()
                .join(",\n"),
        };
        objs.push(format!("    .{} = {{\n{body}\n    }}", e.o));
    }
    let _ = writeln!(c, "{}\n}};\n\n", objs.join(",\n"));
    c += &banner("Object dictionary");
    let _ = writeln!(c, "static {p}_ATTR_OD OD_entry_t {p}List[] = {{");
    for e in &entries {
        let (count, odt) = match e.obj.kind {
            ObjectKind::Var => (1, "ODT_VAR"),
            ObjectKind::Array => (e.vars.len(), "ODT_ARR"),
            ObjectKind::Record => (e.vars.len(), "ODT_REC"),
        };
        let _ = writeln!(
            c,
            "    {{0x{:04X}, 0x{count:02X}, {odt}, &{p}Objs.{}, NULL}},",
            e.index, e.o
        );
    }
    let _ = write!(
        c,
        "    {{0x0000, 0x00, 0, NULL, NULL}}\n}};\n\nstatic OD_t _{p} = {{\n    \
         (sizeof({p}List) / sizeof({p}List[0])) - 1,\n    &{p}List[0]\n}};\n\n\
         OD_t *{p} = &_{p};\n"
    );
    Ok((c, h))
}
