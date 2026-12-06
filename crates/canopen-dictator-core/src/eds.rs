// SPDX-License-Identifier: MIT OR Apache-2.0

//! Import of EDS device descriptions (CiA 306), as written by CANopenEditor
//! and by [`crate::export::eds`].
//!
//! EDS has no place for descriptions, count labels, disabled objects, string
//! lengths, the LSS master flag or the TPDO/RPDO direction of a mappable
//! value (`PDOMapping=1` becomes `optional`), and CANopenEditor writes
//! `;TPDODetectCos` for VARs only. These come back empty or off.
//!
//! A `CompactSubObj=N` array is expanded as CANopenEditor does: sub 0
//! `NrOfObjects` (UNSIGNED8, ro, default N) and subs `{name}01`..`{name}N`
//! with the object's type and access. Unlike CANopenEditor, every sub also
//! gets the object's DefaultValue, LowLimit, HighLimit and PDOMapping, as
//! CiA 306 says, and `[{index}Name]` / `[{index}Value]` override names and
//! defaults.
//!
// TODO: DCF (ParameterValue, node id, baud rate).

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use crate::model::*;

pub fn load(path: &Path) -> Result<ObjectDictionary> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    // EDS files from vendor tools are often Latin-1 rather than UTF-8.
    let text = std::str::from_utf8(bytes).map_or_else(
        |_| bytes.iter().map(|&b| b as char).collect(),
        str::to_string,
    );
    parse(&text).with_context(|| format!("parsing {}", path.display()))
}

/// Keys of one `[section]`, lowercase. CANopenEditor stores data in comment
/// lines (`;StorageLocation=RAM`), so those are kept, `;` included.
pub type Section = HashMap<String, String>;

pub fn sections(text: &str) -> HashMap<String, Section> {
    let mut all: Vec<(String, Section)> = Vec::new();
    for line in text.lines().map(str::trim) {
        let header = line.split_once(';').map_or(line, |(h, _)| h).trim_end();
        if let Some(name) = header.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            all.push((name.trim().to_ascii_lowercase(), Section::new()));
        } else if let (Some((_, s)), Some((k, v))) = (all.last_mut(), line.split_once('=')) {
            s.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    all.into_iter().collect()
}

/// A CiA 306 octal number: a leading 0 and more octal digits.
fn octal(s: &str) -> Option<i128> {
    let digits = s
        .strip_prefix('0')
        .filter(|d| !d.is_empty() && d.bytes().all(|b| matches!(b, b'0'..=b'7')))?;
    i128::from_str_radix(digits, 8).ok()
}

/// An integer key: `0x` hex, octal or decimal.
pub fn num(s: &Section, key: &str) -> Option<i128> {
    let v = s.get(key)?.as_str();
    octal(v).or_else(|| parse_int(v))
}

fn text(s: &Section, key: &str) -> String {
    s.get(key).cloned().unwrap_or_default()
}

/// `mm-dd-yyyy` and `hh:mmAM` as the project timestamp.
pub fn creation_time(date: &str, time: &str) -> Option<String> {
    let mut d = date.split('-').map(|p| p.parse::<u32>().ok());
    let (m, day, y) = (d.next()??, d.next()??, d.next()??);
    let time = time.to_ascii_uppercase();
    let (hm, pm) = match time.strip_suffix("PM") {
        Some(t) => (t, 12),
        None => (time.strip_suffix("AM")?, 0),
    };
    let (h, min) = hm.trim().split_once(':')?;
    let h = h.parse::<u32>().ok()? % 12 + pm;
    let min = min.parse::<u32>().ok()?;
    Some(format!("{y:04}-{m:02}-{day:02}T{h:02}:{min:02}:00"))
}

fn sub_object(s: &Section, sub: u8, ctx: &str) -> Result<SubObject> {
    let data_type = num(s, "datatype")
        .and_then(|i| u16::try_from(i).ok())
        .and_then(DataType::from_cia_index)
        .ok_or_else(|| anyhow!("{ctx}: unsupported DataType {:?}", text(s, "datatype")))?;
    let access = Access::from_short(&text(s, "accesstype").to_ascii_lowercase())
        .filter(|a| *a != Access::No)
        .ok_or_else(|| anyhow!("{ctx}: unsupported AccessType {:?}", text(s, "accesstype")))?;
    // Kept as written, except octal integers, which the model reads as decimal.
    let value = |key| match octal(&text(s, key)) {
        Some(v) if data_type.int_range().is_some() => v.to_string(),
        _ => text(s, key),
    };
    let mut so = SubObject::new(sub, &text(s, "parametername"), data_type, access);
    so.default = value("defaultvalue");
    if data_type == DataType::OctetString {
        // Packed hex in EDS, bytes separated by spaces in the project.
        let hex: Vec<char> = so.default.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes: Vec<String> = hex.chunks(2).map(|b| b.iter().collect()).collect();
        so.default = bytes.join(" ");
    }
    so.min = value("lowlimit");
    so.max = value("highlimit");
    if num(s, "pdomapping").is_some_and(|v| v != 0) {
        so.pdo = PdoMapping::Optional;
    }
    Ok(so)
}

fn object(sections: &HashMap<String, Section>, index: u16) -> Result<Object> {
    let ctx = format!("object 0x{index:04X}");
    let s = sections
        .get(&format!("{index:04x}"))
        .ok_or_else(|| anyhow!("{ctx}: no [{index:04X}] section"))?;
    let kind = match num(s, "objecttype").unwrap_or(7) {
        7 | 2 | 5 => ObjectKind::Var,
        8 => ObjectKind::Array,
        9 | 6 => ObjectKind::Record,
        other => bail!("{ctx}: unsupported ObjectType {other}"),
    };
    let mut obj = Object::new(&text(s, "parametername"), kind);
    obj.storage_group = match text(s, ";storagelocation").as_str() {
        "RAM" => String::new(),
        g => g.to_string(),
    };
    obj.flags_pdo = num(s, ";tpdodetectcos") == Some(1);
    obj.obj_flags = num(s, "objflags")
        .and_then(|f| u32::try_from(f).ok())
        .unwrap_or(0);
    if kind == ObjectKind::Var {
        obj.subs = vec![sub_object(s, 0, &ctx)?];
        return Ok(obj);
    }
    if let Some(n) = num(s, "compactsubobj").filter(|&n| n != 0 && kind == ObjectKind::Array) {
        let n = u8::try_from(n).map_err(|_| anyhow!("{ctx}: bad CompactSubObj {n}"))?;
        let names = sections.get(&format!("{index:04x}name"));
        let values = sections.get(&format!("{index:04x}value"));
        let mut nr = SubObject::new(0, "NrOfObjects", DataType::U8, Access::Ro);
        nr.default = format!("0x{n:02X}");
        obj.subs = vec![nr];
        for sub in 1..=n {
            let key = sub.to_string();
            let mut ss = s.clone();
            ss.insert(
                "parametername".into(),
                names
                    .and_then(|m| m.get(&key))
                    .cloned()
                    .unwrap_or_else(|| format!("{}{sub:02}", obj.name)),
            );
            if let Some(v) = values.and_then(|m| m.get(&key)) {
                ss.insert("defaultvalue".into(), v.clone());
            }
            obj.subs
                .push(sub_object(&ss, sub, &format!("{ctx} sub 0x{sub:02X}"))?);
        }
        return Ok(obj);
    }
    let prefix = format!("{index:04x}sub");
    obj.subs.clear();
    for (name, ss) in sections {
        if let Some(sub) = name.strip_prefix(&prefix) {
            let sub = u8::from_str_radix(sub, 16)
                .map_err(|_| anyhow!("{ctx}: bad section name [{name}]"))?;
            obj.subs
                .push(sub_object(ss, sub, &format!("{ctx} sub 0x{sub:02X}"))?);
        }
    }
    obj.subs.sort_by_key(|s| s.sub);
    Ok(obj)
}

pub fn parse(eds: &str) -> Result<ObjectDictionary> {
    let sections = sections(eds);
    let empty = Section::new();
    let section = |name: &str| sections.get(name).unwrap_or(&empty);
    let mut od = ObjectDictionary::default();

    let f = section("fileinfo");
    od.device.file_version = f.get("fileversion").map_or("1", String::as_str).to_string();
    od.device.description = text(f, "description");
    od.device.created_by = text(f, "createdby");
    od.device.created =
        creation_time(&text(f, "creationdate"), &text(f, "creationtime")).unwrap_or_default();

    let d = section("deviceinfo");
    od.device.vendor_name = text(d, "vendorname");
    od.device.vendor_id = text(d, "vendornumber");
    od.device.product_name = text(d, "productname");
    od.device.product_id = text(d, "productnumber");
    od.device.granularity = num(d, "granularity").unwrap_or(8) as u8;
    od.device.rpdo_count = num(d, "nrofrxpdo").unwrap_or(0) as u16;
    od.device.tpdo_count = num(d, "nroftxpdo").unwrap_or(0) as u16;
    od.device.lss_slave = num(d, "lss_supported") == Some(1);
    od.device.boot_up_master = num(d, "simplebootupmaster") == Some(1);
    od.device.boot_up_slave = num(d, "simplebootupslave") == Some(1);
    for key in d.keys() {
        if let Some(rate) = key.strip_prefix("baudrate_").and_then(|r| r.parse().ok())
            && num(d, key) == Some(1)
        {
            od.device.baud_rates.push(rate);
        }
    }
    od.device.baud_rates.sort();
    let dummies = section("dummyusage");
    for key in dummies.keys() {
        if let Some(t) = key
            .strip_prefix("dummy")
            .and_then(|t| u16::from_str_radix(t, 16).ok())
            && num(dummies, key) == Some(1)
        {
            od.device.dummy_usage.push(t);
        }
    }
    od.device.dummy_usage.sort();

    for list in ["mandatoryobjects", "optionalobjects", "manufacturerobjects"] {
        let s = section(list);
        for key in s
            .keys()
            .filter(|k| *k != "supportedobjects" && !k.starts_with(';'))
        {
            let index = num(s, key)
                .and_then(|i| u16::try_from(i).ok())
                .ok_or_else(|| anyhow!("[{list}] {key}: bad index {:?}", s[key]))?;
            od.objects.insert(index, object(&sections, index)?);
        }
    }
    Ok(od)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keys_and_optional_keys() {
        let od = parse(
            "[deviceinfo]\nBAUDRATE_250=1\nGranularity=010\n\
             [optionalObjects]\n1=4096\n2=0x2000\n\
             [1000]\nparametername=Device type\nDATATYPE=7\naccesstype=RO\n\
             [2000]\nParameterName=Small\nObjectType=0x7\nDataType=0x0005\nAccessType=rw\n\
             DefaultValue=010\nHighLimit=0x20\n",
        )
        .unwrap();
        assert_eq!(od.device.baud_rates, [250]);
        assert_eq!(od.device.granularity, 8);
        let s = &od.objects[&0x1000].subs[0];
        assert_eq!(
            (s.name.as_str(), s.data_type, s.access),
            ("Device type", DataType::U32, Access::Ro)
        );
        assert_eq!((s.default.as_str(), s.pdo), ("", PdoMapping::No));
        let s = &od.objects[&0x2000].subs[0];
        assert_eq!(
            (s.default.as_str(), s.max.as_str(), s.min.as_str()),
            ("8", "0x20", "")
        );
    }
}
