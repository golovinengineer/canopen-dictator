// SPDX-License-Identifier: LGPL-2.1-or-later
// Part of the Rust port of CanFestival objdictgen; see lib.rs for copyright.

//! CanFestival `.dcf` project files (what current upstream `objdictedit`
//! saves): import and export.
//!
//! A DCF is an EDS of the `node.Node` plus `[CanFestivalNode]`,
//! `[CanFestivalParams]`, `[CanFestivalUserMapping]` and
//! `[CanFestivalDS302]` sections. Export writes the node of [`od::to_node`]
//! (`eds_utils.py: GenerateFileContent, GenerateDCFContent`); import builds
//! the node `od` imports (`GenerateNode, LoadNodeFromDCF`).
//!
//! Deviations from upstream: timestamps come from the project; an index's
//! own params are written even when it also has per-sub params (upstream
//! drops them); DOMAIN values are always written as hex; bad params or
//! UserMapping JSON is an error (upstream ignores it); params entries without
//! a truthy value are dropped.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::SystemTime;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Map, Value};

use crate::ds301;
use crate::node::range_capable;
use crate::od::export::{
    mapping_entry, sub_def, sub_def_type, table_default, table_py, type_default,
};
use crate::od::import::{Lookups, eval_base_formula, format_value, from_node};
use crate::od::{self, Py};
use canopen_dictator_core::eds::{Section, creation_time, num, sections};
use canopen_dictator_core::export::eds::eds_time;
use canopen_dictator_core::model::*;

/// The `.dcf` file for `od`, named `file_name`.
pub fn generate(od: &ObjectDictionary, file_name: &str) -> Result<String> {
    let node = od::to_node(od)?;
    let lookups = Lookups::new(&node)?;
    let attr = |name: &str| node.attr(name).and_then(Py::as_str).unwrap_or("");
    let index_of = |k: &Py| k.as_int().unwrap_or_default() as u16;
    let dictionary = items(node.attr("Dictionary"));

    // Mandatory, optional and manufacturer objects.
    let mut groups: [Vec<(u16, String)>; 3] = Default::default();
    let mut identity = [0; 3];
    for (k, value) in dictionary {
        let index = index_of(k);
        let (name, structure, need) = lookups.name_structure_need(index)?;
        let var = |sub: u8, v: &Py| -> Result<(String, String)> {
            let d = lookups.sub(index, sub)?;
            let ty = lookups
                .mapped_type(index, sub)
                .unwrap_or(d.data_type.cia_index());
            let pdo = d.pdo as u8;
            let access = match d.access {
                Access::Rwr | Access::Rww => "rw",
                Access::No => unreachable!("no-access objects were filtered before DCF export"),
                a => a.short(),
            };
            let v = value_text(v, index, d.data_type)?;
            let body = format!(
                "ParameterName={}\nObjectType=0x7\nDataType=0x{ty:04X}\nAccessType={access}\n\
                 DefaultValue={v}\nPDOMapping={pdo}\n",
                d.name
            );
            Ok((d.name, body))
        };
        let mut text = format!("\n[{index:X}]\n");
        if let Py::List(values) = value {
            let count = Py::Int(values.len() as i128);
            let (mut subs, mut n) = (String::new(), 0);
            for (sub, v) in std::iter::once(&count).chain(values).enumerate() {
                let (sub_name, body) = var(sub as u8, v)?;
                if sub_name != "Compatibility Entry" {
                    n += 1;
                    write!(subs, "\n[{index:X}sub{sub:X}]\n{body}")?;
                }
            }
            let ty = match structure & ds301::OD_IDENTICAL_SUBINDEXES {
                0 => 9,
                _ => 8,
            };
            write!(
                text,
                "ParameterName={name}\nObjectType=0x{ty}\nSubNumber={n}\n{subs}"
            )?;
            if index == 0x1018 {
                identity
                    .iter_mut()
                    .zip(values)
                    .for_each(|(i, v)| *i = v.as_int().unwrap_or(0));
            }
        } else {
            text += &var(0, value)?.1;
        }
        let group = match index {
            0x2000..=0x5FFF => 2,
            _ if need => 0,
            _ => 1,
        };
        groups[group].push((index, text));
    }

    let pdos = |r: std::ops::RangeInclusive<u16>| {
        dictionary
            .iter()
            .filter(|(k, _)| r.contains(&index_of(k)))
            .count()
    };
    let (rx, tx) = (pdos(0x1400..=0x15FF), pdos(0x1800..=0x19FF));
    let (time, date) = eds_time(&od.device.created);
    let description = attr("Description").replace('\n', " ");
    let (name, ty, [vendor, product, revision]) = (attr("Name"), attr("Type"), identity);
    let (master, slave) = ((ty == "master") as u8, (ty == "slave") as u8);
    let mut out = format!(
        "[FileInfo]\nFileName={file_name}\nFileVersion=1\nFileRevision=1\nEDSVersion=4.0\n\
         Description={description}\nCreationTime={time}\nCreationDate={date}\n\
         CreatedBy=CANFestival\nModificationTime={time}\nModificationDate={date}\n\
         ModifiedBy=CANFestival\n\n[DeviceInfo]\nVendorName=CANFestival\n\
         VendorNumber=0x{vendor:08X}\nProductName={name}\nProductNumber=0x{product:08X}\n\
         RevisionNumber=0x{revision:08X}\n"
    );
    for rate in [10, 20, 50, 125, 250, 500, 800, 1000] {
        writeln!(out, "BaudRate_{rate}=1")?;
    }
    write!(
        out,
        "SimpleBootUpMaster={master}\nSimpleBootUpSlave={slave}\nGranularity=8\n\
         DynamicChannelsSupported=0\nCompactPDO=0\nGroupMessaging=0\nNrOfRXPDO={rx}\n\
         NrOfTXPDO={tx}\nLSS_Supported=0\n\n[DummyUsage]\nDummy0001=0\n"
    )?;
    for i in 2..=7 {
        writeln!(out, "Dummy000{i}=1")?;
    }
    out += "\n[Comments]\nLines=0\n";
    for (title, group) in std::iter::zip(["Mandatory", "Optional", "Manufacturer"], &groups) {
        let n = group.len();
        write!(out, "\n[{title}Objects]\nSupportedObjects={n}\n")?;
        for (n, (index, _)) in group.iter().enumerate() {
            writeln!(out, "{}=0x{index:04X}", n + 1)?;
        }
        group.iter().for_each(|(_, text)| out += text);
    }

    let (id, size) = (od.canfestival.node_id, od.canfestival.default_string_size);
    let profile = attr("ProfileName");
    write!(
        out,
        "\n[CanFestivalNode]\nNodeName={name}\nNodeType={ty}\nNodeID=0x{id:02X}\n\
         Description={description}\nProfileName={profile}\nDefaultStringSize={size}\n"
    )?;
    // Upstream params have no buffer_size: an entry with nothing else is left out.
    let has_params = |p: &Py| {
        ["comment", "save", "callback"]
            .iter()
            .any(|k| p.get_str(k).is_some())
    };
    let (empty, no) = (Py::Str(String::new()), Py::Bool(false));
    let line = |p: &Py| {
        let get = |key, default| json(p.get_str(key).unwrap_or(default));
        let (comment, save) = (get("comment", &empty), get("save", &no));
        let callback = get("callback", &empty);
        format!("{{\"comment\": {comment}, \"save\": {save}, \"callback\": {callback}}}")
    };
    let mut params = String::new();
    for (k, p) in items(node.attr("ParamsDictionary")) {
        let index = index_of(k);
        if has_params(p) {
            writeln!(params, "0x{index:04X}={}", line(p))?;
        }
        for (k, sub) in items(Some(p)) {
            if let Py::Int(s) = k
                && has_params(sub)
            {
                writeln!(params, "0x{index:04X},0x{s:02X}={}", line(sub))?;
            }
        }
    }
    if !params.is_empty() {
        write!(out, "\n[CanFestivalParams]\n{params}")?;
    }
    let mapping = items(node.attr("UserMapping"));
    if !mapping.is_empty() {
        let keyed = mapping
            .iter()
            .map(|(k, v)| (Py::Str(format!("0x{:04X}", index_of(k))), v.clone()));
        let mapping = json(&Py::Dict(keyed.collect()));
        write!(out, "\n[CanFestivalUserMapping]\nUserMapping={mapping}\n")?;
    }
    if od.canfestival.ds302 {
        out += "\n[CanFestivalDS302]\nEnabled=1\n";
    }
    Ok(out)
}

fn items(p: Option<&Py>) -> &[(Py, Py)] {
    match p {
        Some(Py::Dict(d)) => d,
        _ => &[],
    }
}

/// `CompileValue(compute=False)` as `GenerateFileContent` prints it.
fn value_text(v: &Py, index: u16, t: DataType) -> Result<String> {
    let ctx = format!("object 0x{index:04X}");
    Ok(match v {
        Py::Int(i) => i.to_string(),
        Py::Str(s) if t == DataType::Domain => s.bytes().map(|b| format!("{b:02x}")).collect(),
        Py::Str(f) if f.contains("[base<") => {
            let r = ds301::find(index)
                .and_then(|e| eval_base_formula(f, (index - e.index) as u32))
                .ok_or_else(|| anyhow!("{ctx}: cannot evaluate default {f:?}"))?;
            parse_int(&r).map_or(r, |i| i.to_string())
        }
        v => format_value(v, t, &ctx)?,
    })
}

/// Python `json.dumps` with its default separators and `ensure_ascii`.
fn json(v: &Py) -> String {
    let join = |parts: Vec<String>| parts.join(", ");
    match v {
        Py::None | Py::Object { .. } => "null".into(),
        Py::Bool(b) => b.to_string(),
        Py::Int(i) => i.to_string(),
        Py::Float(f) => f.clone(),
        // serde_json escapes like Python but keeps non-ASCII and DEL.
        Py::Str(s) => {
            let mut o = String::new();
            for c in serde_json::to_string(s).unwrap_or_default().chars() {
                match c {
                    ' '..='~' => o.push(c),
                    _ => c
                        .encode_utf16(&mut [0; 2])
                        .iter()
                        .for_each(|u| o += &format!("\\u{u:04x}")),
                }
            }
            o
        }
        Py::List(l) => format!("[{}]", join(l.iter().map(json).collect())),
        Py::Dict(d) => {
            let key = |k: &Py| json(&Py::Str(k.as_str().map_or_else(|| json(k), Into::into)));
            let items = d.iter().map(|(k, v)| format!("{}: {}", key(k), json(v)));
            format!("{{{}}}", join(items.collect()))
        }
    }
}

fn py(v: &Value) -> Py {
    match v {
        Value::Null => Py::None,
        Value::Bool(b) => Py::Bool(*b),
        Value::Number(n) => n
            .as_i128()
            .map_or_else(|| Py::Float(n.to_string()), Py::Int),
        Value::String(s) => Py::Str(s.clone()),
        Value::Array(a) => Py::List(a.iter().map(py).collect()),
        Value::Object(o) => Py::Dict(o.iter().map(|(k, v)| (Py::Str(k.clone()), py(v))).collect()),
    }
}

/// Like [`parse`], from a file; `device.created` falls back to its mtime.
pub fn load(path: &Path) -> Result<od::Import> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut import = parse(text.trim_start_matches('\u{feff}'))
        .with_context(|| format!("parsing {}", path.display()))?;
    if import.od.device.created.is_empty() {
        let mtime = std::fs::metadata(path).and_then(|m| m.modified());
        import.od.device.created = timestamp(mtime.unwrap_or_else(|_| SystemTime::now()));
    }
    Ok(import)
}

/// Python `int(s, 16)`.
fn hex(s: &str) -> Result<u32, std::num::ParseIntError> {
    let digits = s.strip_prefix("0x").or(s.strip_prefix("0X")).unwrap_or(s);
    u32::from_str_radix(digits, 16)
}

fn required<'a>(s: &'a Section, name: &str, key: &str) -> Result<&'a str> {
    let v = s.get(&key.to_ascii_lowercase()).filter(|v| !v.is_empty());
    v.map(String::as_str)
        .ok_or_else(|| anyhow!("[{name}] {key} missing"))
}

/// Name, type, access and PDO flag of a VAR or DOMAIN section, checked like
/// `ParseEDSFile` and translated like `GenerateNode` (CONST -> ro).
/// (name, DataType as written, its type, access, PDO), a user value-range
/// type resolved to its base type through `user`.
fn var(
    s: &Section,
    name: &str,
    user: &BTreeMap<u16, DataType>,
) -> Result<(String, u16, DataType, Access, bool)> {
    let domain = num(s, "objecttype") == Some(2);
    let ty = match num(s, "datatype") {
        None if domain => 0xF,
        Some(t) if !domain || t == 0xF => t,
        Some(_) => bail!("[{name}] a DOMAIN's DataType must be 0xF"),
        None => bail!("[{name}] DataType missing"),
    };
    let raw = u16::try_from(ty).ok();
    let t = raw.and_then(|r| {
        user.get(&r)
            .copied()
            .or_else(|| DataType::from_cia_index(r))
    });
    let (Some(raw), Some(t)) = (raw, t) else {
        bail!("[{name}] unsupported DataType {:?}", s["datatype"]);
    };
    let access = required(s, name, "AccessType")?.to_ascii_uppercase();
    let access = match access.as_str() {
        "RO" | "CONST" => Access::Ro,
        "WO" => Access::Wo,
        "RW" | "RWR" | "RWW" => Access::Rw,
        a => bail!("[{name}] unsupported AccessType {a}"),
    };
    let pname = required(s, name, "ParameterName")?.to_string();
    Ok((pname, raw, t, access, num(s, "pdomapping") == Some(1)))
}

/// `ParameterValue`, else `DefaultValue`, typed like `ParseEDSFile` and
/// `VerifyValue`; `None` when absent.
fn value(s: &Section, name: &str, t: DataType, warnings: &mut Vec<String>) -> Result<Option<Py>> {
    let keys = [
        ("ParameterValue", "parametervalue"),
        ("DefaultValue", "defaultvalue"),
    ];
    let found = keys
        .into_iter()
        .find_map(|(k, l)| Some((k, l, s.get(l).filter(|v| !v.is_empty())?)));
    let Some((key, lower, v)) = found else {
        return Ok(None);
    };
    let bad = || anyhow!("[{name}] {key} incompatible with DataType");
    Ok(Some(match t {
        // `DecodeDomainValue`
        DataType::Domain => {
            let hex: Vec<u8> = v.bytes().filter(|b| *b != b' ').collect();
            if !hex.len().is_multiple_of(2) || !hex.iter().all(u8::is_ascii_hexdigit) {
                return Ok(Some(Py::Str(v.clone())));
            }
            let digit = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
            let bytes = hex.chunks(2).map(|c| digit(c[0]) << 4 | digit(c[1]));
            match String::from_utf8(bytes.collect()) {
                Ok(text) => Py::Str(text),
                Err(_) => {
                    warnings.push(format!(
                        "[{name}] binary DOMAIN value not supported, left empty"
                    ));
                    return Ok(None);
                }
            }
        }
        DataType::VisibleString | DataType::OctetString | DataType::UnicodeString => {
            Py::Str(v.clone())
        }
        DataType::Real32 | DataType::Real64 => {
            let f = num(s, lower).map(|i| i as f64).or_else(|| v.parse().ok());
            Py::Float(format!("{:?}", f.ok_or_else(bad)?))
        }
        DataType::Boolean => match num(s, lower) {
            Some(0) => Py::Bool(false),
            Some(1) => Py::Bool(true),
            _ => return Err(bad()),
        },
        _ if v.to_ascii_uppercase().starts_with("$NODEID") => {
            if v.len() > 7 && !v[7..].strip_prefix('+').is_some_and(|h| hex(h).is_ok()) {
                return Err(bad());
            }
            Py::Str(format!("\"{v}\""))
        }
        _ => Py::Int(num(s, lower).ok_or_else(bad)?),
    }))
}

/// Like [`load`], from text: `device.created` stays empty if the file has no
/// creation date.
pub fn parse(text: &str) -> Result<od::Import> {
    let all = sections(text);
    let get = |section: &str, key: &str| {
        all.get(section)
            .and_then(|s| s.get(key))
            .map_or("", String::as_str)
    };
    let is_hex =
        |s: &str, n| (1..=n).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit());

    // Index -> its sections: `None` the index's own, `Some(sub)` its subs.
    let mut objects: BTreeMap<u16, BTreeMap<Option<u8>, (&str, &Section)>> = BTreeMap::new();
    for (name, s) in &all {
        let (index, sub) = name
            .split_once("sub")
            .map_or((name.as_str(), None), |(i, s)| (i, Some(s)));
        if is_hex(index, 4) && sub.is_none_or(|s| is_hex(s, 2)) {
            let sub = sub.map(hex).transpose()?.map(|s| s as u8);
            objects
                .entry(hex(index)? as u16)
                .or_default()
                .insert(sub, (name, s));
        }
    }

    // User value-range types: index -> base type (sub 1), when sub 2 and 3 hold the limits.
    let user: BTreeMap<u16, DataType> = objects
        .range(0xA0..=0xFF)
        .filter(|(_, subs)| subs.contains_key(&Some(2)) && subs.contains_key(&Some(3)))
        .filter_map(|(&i, subs)| {
            let t = num(subs.get(&Some(1))?.1, "defaultvalue")?;
            Some((i, DataType::from_cia_index(u16::try_from(t).ok()?)?))
        })
        .filter(|(_, t)| range_capable(*t))
        .collect();
    let mut warnings = Vec::new();
    let (mut dictionary, mut mapping) = (Vec::new(), BTreeMap::new());
    for (&index, sections) in &objects {
        let key = Py::Int(index.into());
        if let Some(&t) = user.get(&index) {
            let mut limit = |sub| -> Result<Py> {
                let (name, s) = sections[&Some(sub)];
                value(s, name, t, &mut warnings)?
                    .ok_or_else(|| anyhow!("[{name}] the limit has no value"))
            };
            let ty = Py::Int(t.cia_index().into());
            dictionary.push((key, Py::List(vec![ty, limit(2)?, limit(3)?])));
            continue;
        }
        if index < 0x1000 {
            // from_node warns about these and skips them.
            dictionary.push((key, Py::None));
            continue;
        }
        let &(name, section) = sections
            .get(&None)
            .ok_or_else(|| anyhow!("object 0x{index:04X}: no [{index:X}] section"))?;
        let table = ds301::find(index);
        // `GetDefaultValue`
        let default = |sub, t| match table.and_then(|e| ds301::sub_info(e, sub)) {
            Some(i) => table_default(i.default, DataType::from_cia_index(i.ty).unwrap_or(t)),
            None => type_default(t),
        };
        let list = match num(section, "objecttype").unwrap_or(7) {
            2 | 7 => false,
            8 | 9 if num(section, "subnumber").is_some_and(|n| n > 0) => true,
            8 | 9 => bail!("object 0x{index:04X}: ARRAY/RECORD needs a SubNumber"),
            n => bail!("object 0x{index:04X}: unsupported ObjectType {n}"),
        };
        let pname = required(section, name, "ParameterName")?;
        let last = sections.keys().max().copied().flatten().unwrap_or(0);
        let (subs, mut defs): (Vec<_>, _) = match list {
            true => (
                (1..=last).map(|i| (i, sections.get(&Some(i)))).collect(),
                vec![sub_def(
                    "Number of Entries",
                    DataType::U8,
                    Access::Ro,
                    false,
                )],
            ),
            false => (vec![(0, sections.get(&None))], vec![]),
        };
        let mut values = Vec::new();
        for (sub, s) in subs {
            let (def, v) = match s {
                Some(&(name, s)) => {
                    let (pname, ty, t, access, pdo) = var(s, name, &user)?;
                    let v = value(s, name, t, &mut warnings)?.unwrap_or_else(|| default(sub, t));
                    (sub_def_type(&pname, ty, access, pdo), v)
                }
                None => (
                    sub_def("Compatibility Entry", DataType::U8, Access::Rw, false),
                    default(sub, DataType::U8),
                ),
            };
            defs.push(def);
            values.push(v);
        }
        if table.is_none() {
            mapping.insert(index, mapping_entry(pname, if list { 3 } else { 1 }, defs));
        }
        let value = match list {
            true => Py::List(values),
            false => values.remove(0),
        };
        dictionary.push((key, value));
    }
    // A table the file's own sections contradict (another kind, type or an
    // extra subindex) is left out, so that the objects stay as they are there.
    let fits = |table: &'static [ds301::EntryInfo]| {
        mapping.iter().all(|(&index, def)| {
            let Some(e) = ds301::find_in(table, index) else {
                return true;
            };
            let Some(Py::List(subs)) = def.get_str("values") else {
                return false;
            };
            let list = e.structure & ds301::OD_MULTIPLE_SUBINDEXES != 0;
            let filler = Py::Str("Compatibility Entry".into());
            def.get_str("struct") == Some(&Py::Int(if list { 3 } else { 1 }))
                && subs.iter().zip(0..).all(|(s, sub)| {
                    ds301::sub_info(e, sub).is_some_and(|i| {
                        s.get_str("type") == Some(&Py::Int(i.ty.into()))
                            || s.get_str("name") == Some(&filler)
                    })
                })
        })
    };
    let mut profile = ds301::profile(get("canfestivalnode", "profilename"));
    if !fits(profile) {
        profile = &[]; // from_node warns
    }
    let mut ds302 = ds301::ds302(get("canfestivalds302", "enabled") == "1");
    if !fits(ds302) {
        ds302 = &[];
        warnings.push(
            "the file's DS-302 objects differ from Dictator's table: DS-302 not kept, they stay as the file defines them".into(),
        );
    }
    if let Some(json) = all
        .get("canfestivalusermapping")
        .and_then(|s| s.get("usermapping"))
    {
        let overlay: Map<String, Value> =
            serde_json::from_str(json).context("[CanFestivalUserMapping] UserMapping")?;
        for (k, v) in &overlay {
            let index =
                u16::try_from(hex(k)?).with_context(|| format!("UserMapping index {k:?}"))?;
            mapping.insert(index, py(v));
        }
    }

    let mut params: BTreeMap<u16, Vec<(Py, Py)>> = BTreeMap::new();
    let lines = all.get("canfestivalparams").into_iter().flatten();
    for (k, v) in lines.filter(|(k, _)| !k.starts_with(';')) {
        let line = || -> Result<(u16, Vec<(Py, Py)>)> {
            let json: Map<String, Value> = serde_json::from_str(v)?;
            let field =
                |f: &str| Some((Py::Str(f.into()), json.get(f).map(py).filter(Py::truthy)?));
            let fields = ["comment", "save", "callback"]
                .into_iter()
                .filter_map(field)
                .collect();
            let (index, fields) = match k.split_once(',') {
                Some((i, s)) => (
                    i,
                    vec![(Py::Int(u8::try_from(hex(s)?)?.into()), Py::Dict(fields))],
                ),
                None => (k.as_str(), fields),
            };
            Ok((u16::try_from(hex(index)?)?, fields))
        };
        let (index, fields) = line().with_context(|| format!("[CanFestivalParams] {k}={v}"))?;
        params.entry(index).or_default().extend(fields);
    }

    let params = params
        .into_iter()
        .map(|(i, p)| (Py::Int(i.into()), Py::Dict(p)));
    let mapping = mapping.into_iter().map(|(i, m)| (Py::Int(i.into()), m));
    let s = |key| Py::Str(get("canfestivalnode", key).to_string());
    let mut attrs = vec![
        ("Name".to_string(), s("nodename")),
        ("Type".to_string(), s("nodetype")),
        ("Description".to_string(), s("description")),
        ("Dictionary".to_string(), Py::Dict(dictionary)),
        ("ParamsDictionary".to_string(), Py::Dict(params.collect())),
        ("UserMapping".to_string(), Py::Dict(mapping.collect())),
        ("ProfileName".to_string(), s("profilename")),
        ("Profile".to_string(), table_py(profile)),
        ("DS302".to_string(), table_py(ds302)),
    ];
    let size = get("canfestivalnode", "defaultstringsize");
    if !size.is_empty() {
        let size = parse_int(size).ok_or_else(|| anyhow!("bad DefaultStringSize {size:?}"))?;
        attrs.push(("DefaultStringSize".to_string(), Py::Int(size)));
    }
    let (module, class) = ("node".into(), "Node".into());
    let mut import = from_node(&Py::Object {
        module,
        class,
        attrs,
    })?;
    import.warnings.splice(0..0, warnings);

    let id = match get("canfestivalnode", "nodeid") {
        "" => 0,
        id => parse_int(id).ok_or_else(|| anyhow!("bad NodeID {id:?}"))?,
    };
    import.od.canfestival.node_id =
        u8::try_from(id).map_err(|_| anyhow!("NodeID {id} does not fit u8"))?;
    let info = |key| get("fileinfo", key);
    import.od.device.created =
        creation_time(info("creationdate"), info("creationtime")).unwrap_or_default();
    Ok(import)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(index: u16, ty: u16, extra: &str) -> String {
        format!(
            "[{index:X}]\nParameterName=V\nObjectType=0x7\nDataType=0x{ty:04X}\nAccessType=rw\n{extra}\n"
        )
    }

    #[test]
    fn json_is_ascii_like_python() {
        let s = Py::Str("é😀\"\\\n\u{1}\u{7f}".into());
        assert_eq!(json(&s), r#""\u00e9\ud83d\ude00\"\\\n\u0001\u007f""#);
        let d = Py::Dict(vec![(Py::Int(1), Py::List(vec![Py::Bool(true), Py::None]))]);
        assert_eq!(json(&d), r#"{"1": [true, null]}"#);
    }

    #[test]
    fn values_are_typed_like_verify_value() {
        let text = [
            var(0x2000, 7, "ParameterValue=\nDefaultValue=5"),
            var(0x2001, 7, "DefaultValue="),
            var(0x2002, 8, "DefaultValue=0x10"),
            var(0x2003, 0xF, "DefaultValue=CAFE"),
            var(0x2004, 0xF, "DefaultValue=6869"),
        ];
        let import = parse(&text.concat()).unwrap();
        let default = |i| import.od.objects[&i].subs[0].default.as_str();
        assert_eq!(default(0x2000), "0x00000005");
        assert_eq!(default(0x2001), "0x00000000");
        assert_eq!(default(0x2002), "16.0");
        assert_eq!(default(0x2003), "");
        assert_eq!(default(0x2004), "hi");
        assert!(
            import.warnings[0].contains("binary DOMAIN"),
            "{:?}",
            import.warnings
        );
    }

    #[test]
    fn bad_files_are_errors() {
        let err = |text: &str| format!("{:#}", parse(text).unwrap_err());
        assert!(err("[CanFestivalNode]\nNodeID=0x100\n").contains("does not fit u8"));
        assert!(err("[2000]\nParameterName=V\nAccessType=rw\n").contains("DataType missing"));
        assert!(err(&var(0x2000, 7, "DefaultValue=$NODEID+x")).contains("incompatible"));
    }

    #[test]
    fn description_is_one_line() {
        let mut od = ObjectDictionary::default();
        od.device.description = "a\nb".into();
        let text = generate(&od, "x.dcf").unwrap();
        assert_eq!(parse(&text).unwrap().od.device.description, "a b");
    }
}
