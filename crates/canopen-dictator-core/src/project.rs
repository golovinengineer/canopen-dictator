// SPDX-License-Identifier: MIT OR Apache-2.0

//! Native project file (`*.objdict`; `*.objdict.toml` is read too).
//!
//! The file is written by hand rather than through a TOML serializer so the
//! output is stable and diff-friendly: objects sorted by index, hex indexes,
//! one line per subindex, fixed key order, no timestamps, no column padding
//! (padding would re-align a whole object when one name changes).
//!
//! ```toml
//! format = 1
//!
//! [export]                   # optional (after [canfestival]); paths are relative to the project file
//! stack = "canopennode"
//! c = "generated/OD.c"
//! eds = "generated/device.eds"
//!
//! [object.0x1000]            # VAR: value fields sit on the object itself
//! name = "Device type"
//! kind = "var"
//! type = "u32"
//! access = "ro"
//! default = "0x00000000"
//!
//! [object.0x2101]            # ARRAY / RECORD: one inline table per subindex
//! name = "Demo record"
//! kind = "record"
//! sub = [
//!   { sub = 0x00, name = "Highest sub-index supported", type = "u8", access = "ro", default = "0x06" },
//!   { sub = 0x01, name = "Status", type = "u8", access = "ro", pdo = "tpdo", default = "0x00" },
//! ]
//!
//! [object.0x2101.doc]        # per-subindex descriptions, only when present
//! 0x01 = "Device status"
//! ```
//!
// TODO: preserve user comments and unknown keys on save (toml_edit).

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use toml::{Table, Value};

use crate::model::*;

/// When to raise it: docs/ARCHITECTURE.md, "Project file format".
pub const FORMAT_VERSION: i64 = 3;
pub const EXTENSION: &str = "objdict";

pub fn load(path: &Path) -> Result<ObjectDictionary> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    from_toml(&text).with_context(|| format!("parsing {}", path.display()))
}

pub fn save(od: &ObjectDictionary, path: &Path) -> Result<()> {
    std::fs::write(path, to_toml(od)).with_context(|| format!("writing {}", path.display()))
}

// ---------------------------------------------------------------- writing

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Single-line text as a basic string, multi-line text as `"""` block.
fn quote_text(s: &str) -> String {
    if !s.contains('\n') {
        return quote(s);
    }
    let escape_quotes = s.contains("\"\"") || s.ends_with('"');
    let mut out = String::from("\"\"\"\n");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' if escape_quotes => out.push_str("\\\""),
            '\n' | '\t' => out.push(c),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push_str("\"\"\"");
    out
}

/// `key = value` pairs of one subindex, in fixed order, skipping defaults.
fn sub_fields(s: &SubObject, with_sub: bool, with_name: bool) -> Vec<(&'static str, String)> {
    let mut f = Vec::new();
    if with_sub {
        f.push(("sub", format!("0x{:02X}", s.sub)));
    }
    if with_name {
        f.push(("name", quote(&s.name)));
    }
    f.push(("type", quote(s.data_type.short())));
    f.push(("access", quote(s.access.short())));
    if s.pdo != PdoMapping::No {
        f.push(("pdo", quote(s.pdo.short())));
    }
    if !s.default.is_empty() {
        f.push(("default", quote(&s.default)));
    }
    if !s.min.is_empty() {
        f.push(("min", quote(&s.min)));
    }
    if !s.max.is_empty() {
        f.push(("max", quote(&s.max)));
    }
    if s.save {
        f.push(("save", "true".into()));
    }
    if s.string_length_min != 0 {
        f.push(("string_length_min", s.string_length_min.to_string()));
    }
    if s.srdo != Srdo::No {
        f.push(("srdo", quote(s.srdo.short())));
    }
    f
}

pub fn to_toml(od: &ObjectDictionary) -> String {
    let mut o = String::new();
    let d = &od.device;
    // Format 3 added srdo, profile and ds302; format 2 added the boot-up flags and obj_flags.
    // Files without newer keys stay readable by older builds.
    let format = if !od.canfestival.profile.is_empty()
        || od.canfestival.ds302
        || od
            .objects
            .values()
            .any(|o| o.subs.iter().any(|s| s.srdo != Srdo::No))
    {
        3
    } else if d.boot_up_master || d.boot_up_slave || od.objects.values().any(|o| o.obj_flags != 0) {
        2
    } else {
        1
    };
    let _ = writeln!(o, "format = {format}\n");
    let _ = writeln!(o, "[device]");
    let _ = writeln!(o, "vendor_name = {}", quote(&d.vendor_name));
    let _ = writeln!(o, "vendor_id = {}", quote(&d.vendor_id));
    let _ = writeln!(o, "product_name = {}", quote(&d.product_name));
    let _ = writeln!(o, "product_id = {}", quote(&d.product_id));
    let _ = writeln!(o, "description = {}", quote_text(&d.description));
    let _ = writeln!(o, "file_version = {}", quote(&d.file_version));
    let _ = writeln!(o, "created_by = {}", quote(&d.created_by));
    let _ = writeln!(o, "created = {}", quote(&d.created));
    let rates: Vec<String> = d.baud_rates.iter().map(|b| b.to_string()).collect();
    let _ = writeln!(o, "baud_rates = [{}]", rates.join(", "));
    let _ = writeln!(o, "granularity = {}", d.granularity);
    let _ = writeln!(o, "rpdo_count = {}", d.rpdo_count);
    let _ = writeln!(o, "tpdo_count = {}", d.tpdo_count);
    if d.lss_slave {
        let _ = writeln!(o, "lss_slave = true");
    }
    if d.lss_master {
        let _ = writeln!(o, "lss_master = true");
    }
    if d.boot_up_master {
        let _ = writeln!(o, "boot_up_master = true");
    }
    if d.boot_up_slave {
        let _ = writeln!(o, "boot_up_slave = true");
    }
    if !d.dummy_usage.is_empty() {
        let dummies: Vec<String> = d.dummy_usage.iter().map(|t| t.to_string()).collect();
        let _ = writeln!(o, "dummy_usage = [{}]", dummies.join(", "));
    }

    let c = &od.canfestival;
    let _ = writeln!(o, "\n[canfestival]");
    let _ = writeln!(o, "node_name = {}", quote(&c.node_name));
    let _ = writeln!(o, "node_id = {}", c.node_id);
    let _ = writeln!(o, "node_type = {}", quote(c.node_type.short()));
    let _ = writeln!(o, "default_string_size = {}", c.default_string_size);
    if !c.profile.is_empty() {
        let _ = writeln!(o, "profile = {}", quote(&c.profile));
    }
    if c.ds302 {
        let _ = writeln!(o, "ds302 = true");
    }

    let e = &od.export;
    if e.stack.is_some()
        || !e.c.is_empty()
        || !e.od.is_empty()
        || !e.dcf.is_empty()
        || !e.eds.is_empty()
        || !e.cia_dcf.is_empty()
        || !e.md.is_empty()
        || !e.xdd.is_empty()
    {
        let _ = writeln!(o, "\n[export]");
        if let Some(stack) = e.stack {
            let _ = writeln!(o, "stack = {}", quote(stack.short()));
        }
        for (key, path) in [
            ("c", &e.c),
            ("od", &e.od),
            ("dcf", &e.dcf),
            ("eds", &e.eds),
            ("cia_dcf", &e.cia_dcf),
            ("md", &e.md),
            ("xdd", &e.xdd),
        ] {
            if !path.is_empty() {
                let _ = writeln!(o, "{key} = {}", quote(path));
            }
        }
    }

    for (index, obj) in &od.objects {
        let _ = writeln!(o, "\n[object.0x{index:04X}]");
        let _ = writeln!(o, "name = {}", quote(&obj.name));
        let _ = writeln!(o, "kind = {}", quote(obj.kind.short()));
        if obj.disabled {
            let _ = writeln!(o, "disabled = true");
        }
        if obj.callback {
            let _ = writeln!(o, "callback = true");
        }
        if !obj.storage_group.is_empty() {
            let _ = writeln!(o, "storage_group = {}", quote(&obj.storage_group));
        }
        if !obj.count_label.is_empty() {
            let _ = writeln!(o, "count_label = {}", quote(&obj.count_label));
        }
        if obj.flags_pdo {
            let _ = writeln!(o, "flags_pdo = true");
        }
        if obj.obj_flags != 0 {
            let _ = writeln!(o, "obj_flags = {}", obj.obj_flags);
        }
        if !obj.description.is_empty() {
            let _ = writeln!(o, "description = {}", quote_text(&obj.description));
        }
        if obj.kind == ObjectKind::Var {
            if let Some(s) = obj.subs.first() {
                for (k, v) in sub_fields(s, false, false) {
                    let _ = writeln!(o, "{k} = {v}");
                }
            }
            continue;
        }
        let _ = writeln!(o, "sub = [");
        for s in &obj.subs {
            let fields: Vec<String> = sub_fields(s, true, true)
                .into_iter()
                .map(|(k, v)| format!("{k} = {v}"))
                .collect();
            let _ = writeln!(o, "  {{ {} }},", fields.join(", "));
        }
        let _ = writeln!(o, "]");
        if obj.subs.iter().any(|s| !s.description.is_empty()) {
            let _ = writeln!(o, "\n[object.0x{index:04X}.doc]");
            for s in obj.subs.iter().filter(|s| !s.description.is_empty()) {
                let _ = writeln!(o, "0x{:02X} = {}", s.sub, quote_text(&s.description));
            }
        }
    }
    o
}

// ---------------------------------------------------------------- reading

fn get_str(t: &Table, key: &str) -> String {
    t.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn get_int(t: &Table, key: &str) -> Option<i64> {
    t.get(key).and_then(Value::as_integer)
}

fn get_bool(t: &Table, key: &str) -> bool {
    t.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Defaults/limits may be written as TOML strings or bare numbers.
fn get_value(t: &Table, key: &str) -> String {
    match t.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Integer(i)) => i.to_string(),
        Some(Value::Float(f)) => f.to_string(),
        Some(Value::Boolean(b)) => (*b as u8).to_string(),
        _ => String::new(),
    }
}

fn parse_hex_key(key: &str) -> Option<u32> {
    let k = key.trim();
    match k.strip_prefix("0x").or_else(|| k.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => k.parse().ok(),
    }
}

fn read_sub(t: &Table, sub: u8, name: String, ctx: &str) -> Result<SubObject> {
    let ty = get_str(t, "type");
    let data_type =
        DataType::from_short(&ty).ok_or_else(|| anyhow!("{ctx}: unknown type {ty:?}"))?;
    let acc = t.get("access").and_then(Value::as_str).unwrap_or("rw");
    let access = Access::from_short(acc).ok_or_else(|| anyhow!("{ctx}: unknown access {acc:?}"))?;
    let pdo = t.get("pdo").and_then(Value::as_str).unwrap_or("no");
    let pdo = PdoMapping::from_short(pdo).ok_or_else(|| anyhow!("{ctx}: unknown pdo {pdo:?}"))?;
    let srdo = t.get("srdo").and_then(Value::as_str).unwrap_or("no");
    let srdo = Srdo::from_short(srdo).ok_or_else(|| anyhow!("{ctx}: unknown srdo {srdo:?}"))?;
    Ok(SubObject {
        sub,
        name,
        data_type,
        access,
        pdo,
        default: get_value(t, "default"),
        min: get_value(t, "min"),
        max: get_value(t, "max"),
        description: String::new(),
        save: get_bool(t, "save"),
        string_length_min: get_int(t, "string_length_min").unwrap_or(0).max(0) as u32,
        srdo,
    })
}

pub fn from_toml(text: &str) -> Result<ObjectDictionary> {
    // Multi-line strings would keep the \r of CRLF line endings.
    let root: Table = text.replace("\r\n", "\n").parse()?;
    match root.get("format") {
        Some(Value::Integer(1..=FORMAT_VERSION)) => {}
        Some(Value::Integer(v)) if *v > FORMAT_VERSION => bail!(
            "project format {v} needs a newer Dictator; {} reads formats up to {FORMAT_VERSION}, \
             so update it (in CI, the GitHub Action's tag or `version` input, or \
             `DICTATOR_VERSION` in the GitLab example)",
            env!("CARGO_PKG_VERSION")
        ),
        Some(Value::Integer(v)) => bail!("unknown project format {v}"),
        Some(v) => bail!("project format must be a whole number, not {v}"),
        None => bail!("not an object dictionary project (no `format` key)"),
    }
    let mut od = ObjectDictionary::default();
    let empty = Table::new();

    let d = root
        .get("device")
        .and_then(Value::as_table)
        .unwrap_or(&empty);
    od.device = DeviceInfo {
        vendor_name: get_str(d, "vendor_name"),
        vendor_id: get_value(d, "vendor_id"),
        product_name: get_str(d, "product_name"),
        product_id: get_value(d, "product_id"),
        description: get_str(d, "description"),
        file_version: get_value(d, "file_version"),
        created_by: get_str(d, "created_by"),
        created: get_str(d, "created"),
        baud_rates: d
            .get("baud_rates")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_integer())
                    .map(|v| v as u32)
                    .collect()
            })
            .unwrap_or_default(),
        granularity: get_int(d, "granularity").unwrap_or(8) as u8,
        rpdo_count: get_int(d, "rpdo_count").unwrap_or(0) as u16,
        tpdo_count: get_int(d, "tpdo_count").unwrap_or(0) as u16,
        lss_slave: get_bool(d, "lss_slave"),
        lss_master: get_bool(d, "lss_master"),
        boot_up_master: get_bool(d, "boot_up_master"),
        boot_up_slave: get_bool(d, "boot_up_slave"),
        dummy_usage: d
            .get("dummy_usage")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_integer())
                    .map(|v| v as u16)
                    .collect()
            })
            .unwrap_or_default(),
    };

    let c = root
        .get("canfestival")
        .and_then(Value::as_table)
        .unwrap_or(&empty);
    let profile = get_str(c, "profile");
    if !profile.is_empty() && !CF_PROFILES.contains(&profile.as_str()) {
        bail!(
            "unknown CanFestival profile {profile:?} (supported: {})",
            CF_PROFILES.join(", ")
        );
    }
    od.canfestival = CfSettings {
        node_name: get_str(c, "node_name"),
        node_id: get_int(c, "node_id").unwrap_or(0) as u8,
        node_type: match c.get("node_type").and_then(Value::as_str) {
            Some("master") => NodeType::Master,
            _ => NodeType::Slave,
        },
        default_string_size: get_int(c, "default_string_size").unwrap_or(10) as u32,
        profile,
        ds302: get_bool(c, "ds302"),
    };

    let e = root
        .get("export")
        .and_then(Value::as_table)
        .unwrap_or(&empty);
    let stack = e
        .get("stack")
        .and_then(Value::as_str)
        .map(|s| {
            Stack::from_short(s).ok_or_else(|| {
                anyhow!("unknown stack {s} (supported: co_stack, canopennode, canfestival)")
            })
        })
        .transpose()?;
    od.export = ExportSetup {
        stack,
        c: get_str(e, "c"),
        od: get_str(e, "od"),
        dcf: get_str(e, "dcf"),
        eds: get_str(e, "eds"),
        cia_dcf: get_str(e, "cia_dcf"),
        md: get_str(e, "md"),
        xdd: get_str(e, "xdd"),
    };

    let objects = root
        .get("object")
        .and_then(Value::as_table)
        .unwrap_or(&empty);
    for (key, value) in objects {
        let index = parse_hex_key(key)
            .filter(|i| *i <= 0xFFFF)
            .ok_or_else(|| anyhow!("bad object index {key:?}"))? as u16;
        let ctx = format!("object 0x{index:04X}");
        let t = value
            .as_table()
            .ok_or_else(|| anyhow!("{ctx}: not a table"))?;
        let kind = get_str(t, "kind");
        let kind =
            ObjectKind::from_short(&kind).ok_or_else(|| anyhow!("{ctx}: unknown kind {kind:?}"))?;
        let mut obj = Object {
            name: get_str(t, "name"),
            kind,
            disabled: get_bool(t, "disabled"),
            callback: get_bool(t, "callback"),
            description: get_str(t, "description"),
            storage_group: get_str(t, "storage_group"),
            count_label: get_str(t, "count_label"),
            flags_pdo: get_bool(t, "flags_pdo"),
            obj_flags: get_int(t, "obj_flags").unwrap_or(0) as u32,
            subs: Vec::new(),
        };
        if kind == ObjectKind::Var {
            obj.subs.push(read_sub(t, 0, obj.name.clone(), &ctx)?);
        } else {
            let subs = t.get("sub").and_then(Value::as_array);
            for (i, sv) in subs.into_iter().flatten().enumerate() {
                let st = sv
                    .as_table()
                    .ok_or_else(|| anyhow!("{ctx}: sub entry {i} is not a table"))?;
                let sub = get_int(st, "sub")
                    .filter(|s| (0..=255).contains(s))
                    .ok_or_else(|| anyhow!("{ctx}: sub entry {i} has no valid `sub`"))?
                    as u8;
                let sctx = format!("{ctx} sub 0x{sub:02X}");
                if obj.subs.iter().any(|s| s.sub == sub) {
                    bail!("{sctx}: defined twice");
                }
                obj.subs
                    .push(read_sub(st, sub, get_str(st, "name"), &sctx)?);
            }
            obj.subs.sort_by_key(|s| s.sub);
            if let Some(doc) = t.get("doc").and_then(Value::as_table) {
                for (k, v) in doc {
                    let sub =
                        parse_hex_key(k).ok_or_else(|| anyhow!("{ctx}: bad doc key {k:?}"))?;
                    if let Some(s) = obj.subs.iter_mut().find(|s| s.sub as u32 == sub) {
                        s.description = v.as_str().unwrap_or_default().to_string();
                    }
                }
            }
        }
        od.objects.insert(index, obj);
    }
    Ok(od)
}
