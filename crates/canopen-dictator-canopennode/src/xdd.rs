// SPDX-License-Identifier: MIT OR Apache-2.0

//! Import and export of CANopen XDD device descriptions (CiA 311), as
//! written by CANopenEditor / libedssharp.
//!
//! The XDD splits every object across two lists: `CANopenObjectList` (index,
//! name, object type, PDO mapping) and `parameterList` (data type, access,
//! default, limits, description, `CO_*` properties), joined by `uniqueIDRef`.
//! The export lays the file out as CANopenEditor does and carries what the
//! import reads, disabled objects included (`CO_disabled`).
//!
// TODO: XDC/XPD variants (actualValue, node id, parameter groups).

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use roxmltree::{Document, Node};

use canopen_dictator_core::model::*;

pub fn load(path: &Path) -> Result<ObjectDictionary> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    parse(&text).with_context(|| format!("parsing {}", path.display()))
}

#[derive(Default)]
struct Param {
    data_type: Option<DataType>,
    access: Option<Access>,
    default: String,
    min: String,
    max: String,
    description: String,
    props: HashMap<String, String>,
}

fn xdd_type(tag: &str) -> Option<DataType> {
    Some(match tag {
        "BOOL" => DataType::Boolean,
        "SINT" => DataType::I8,
        "INT" => DataType::I16,
        "DINT" => DataType::I32,
        "LINT" => DataType::I64,
        "USINT" | "BYTE" | "CHAR" => DataType::U8,
        "UINT" | "WORD" => DataType::U16,
        "UDINT" | "DWORD" => DataType::U32,
        "ULINT" | "LWORD" => DataType::U64,
        "REAL" => DataType::Real32,
        "LREAL" => DataType::Real64,
        "STRING" => DataType::VisibleString,
        "WSTRING" => DataType::UnicodeString,
        // CANopenEditor writes OCTET_STRING and DOMAIN alike as BITSTRING;
        // `parse_param` tells them apart by the default, as it does.
        "BITSTRING" => DataType::OctetString,
        _ => return None,
    })
}

fn xdd_access(s: &str) -> Access {
    match s {
        "const" => Access::Const,
        "write" => Access::Wo,
        "readWrite" => Access::Rw,
        "readWriteInput" => Access::Rwr,
        "readWriteOutput" => Access::Rww,
        "noAccess" => Access::No,
        _ => Access::Ro, // "read" or unknown
    }
}

fn xdd_pdo(s: &str) -> PdoMapping {
    match s {
        "optional" | "default" => PdoMapping::Optional,
        "TPDO" => PdoMapping::Tpdo,
        "RPDO" => PdoMapping::Rpdo,
        _ => PdoMapping::No,
    }
}

fn children<'a>(n: Node<'a, 'a>, name: &'static str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn child<'a>(n: Node<'a, 'a>, name: &'static str) -> Option<Node<'a, 'a>> {
    children(n, name).next()
}

fn find<'a>(doc: &'a Document<'a>, name: &str) -> Option<Node<'a, 'a>> {
    doc.descendants()
        .find(|n| n.is_element() && n.tag_name().name() == name)
}

fn text(n: Node) -> String {
    n.text().unwrap_or("").to_string()
}

fn parse_param(n: Node) -> Param {
    let mut p = Param {
        access: n.attribute("access").map(xdd_access),
        ..Default::default()
    };
    for c in n.children().filter(|c| c.is_element()) {
        match c.tag_name().name() {
            "description" => p.description = text(c),
            "label" | "dataTypeIDRef" => {}
            "defaultValue" => p.default = c.attribute("value").unwrap_or("").to_string(),
            "allowedValues" => {
                if let Some(r) = child(c, "range") {
                    if let Some(v) = child(r, "minValue") {
                        p.min = v.attribute("value").unwrap_or("").to_string();
                    }
                    if let Some(v) = child(r, "maxValue") {
                        p.max = v.attribute("value").unwrap_or("").to_string();
                    }
                }
            }
            "property" => {
                if let (Some(k), Some(v)) = (c.attribute("name"), c.attribute("value")) {
                    p.props.insert(k.to_string(), v.to_string());
                }
            }
            tag => {
                if let Some(t) = xdd_type(tag) {
                    p.data_type = Some(t);
                }
            }
        }
    }
    // libEDSsharp: BITSTRING with a default is an OCTET_STRING (hex bytes),
    // without one a DOMAIN.
    if p.data_type == Some(DataType::OctetString) && p.default.is_empty() {
        p.data_type = Some(DataType::Domain);
    }
    p
}

pub fn parse(xml: &str) -> Result<ObjectDictionary> {
    let doc = Document::parse(xml)?;
    let mut od = ObjectDictionary::default();

    // --- device identity / file info -------------------------------------
    if let Some(id) = find(&doc, "DeviceIdentity") {
        let get = |name| child(id, name).map(text).unwrap_or_default();
        od.device.vendor_name = get("vendorName");
        od.device.vendor_id = get("vendorID");
        od.device.product_name = get("productName");
        od.device.product_id = get("productID");
        if let Some(pt) = child(id, "productText") {
            od.device.description = child(pt, "description").map(text).unwrap_or_default();
        }
    }
    if let Some(body) = find(&doc, "ProfileBody") {
        od.device.file_version = body.attribute("fileVersion").unwrap_or("1").to_string();
        od.device.created_by = body.attribute("fileCreator").unwrap_or("").to_string();
        // fileCreationDate="2026-05-06" fileCreationTime="11:40:09.0000000+03:00"
        let date = body.attribute("fileCreationDate").unwrap_or("");
        let time = body.attribute("fileCreationTime").unwrap_or("");
        if date.len() == 10 && time.len() >= 8 {
            od.device.created = format!("{date}T{}", &time[..8]);
        }
    }
    for b in doc
        .descendants()
        .filter(|n| n.tag_name().name() == "supportedBaudRate")
    {
        // "1000 Kbps"
        if let Some(v) = b
            .attribute("value")
            .and_then(|v| v.split_whitespace().next())
            .and_then(|v| v.parse().ok())
        {
            od.device.baud_rates.push(v);
        }
    }
    od.device.granularity = 8;
    if let Some(f) = find(&doc, "CANopenGeneralFeatures") {
        let num = |name: &str| f.attribute(name).and_then(|v| v.parse::<u16>().ok());
        od.device.granularity = num("granularity").unwrap_or(8) as u8;
        od.device.rpdo_count = num("nrOfRxPDO").unwrap_or(0);
        od.device.tpdo_count = num("nrOfTxPDO").unwrap_or(0);
        od.device.boot_up_slave = f.attribute("bootUpSlave") == Some("true");
        od.device.lss_slave = f.attribute("layerSettingServiceSlave") == Some("true");
    }
    if let Some(f) = find(&doc, "CANopenMasterFeatures") {
        od.device.boot_up_master = f.attribute("bootUpMaster") == Some("true");
        od.device.lss_master = f.attribute("layerSettingServiceMaster") == Some("true");
    }
    // <dummy entry="Dummy0005=1" />
    for d in doc.descendants().filter(|n| n.tag_name().name() == "dummy") {
        if let Some((name, on)) = d.attribute("entry").and_then(|e| e.split_once('='))
            && on.trim() == "1"
            && let Some(t) = name
                .trim()
                .strip_prefix("Dummy")
                .and_then(|t| t.parse().ok())
        {
            od.device.dummy_usage.push(t);
        }
    }

    // --- parameters by unique id -----------------------------------------
    let mut params: HashMap<&str, Param> = HashMap::new();
    if let Some(list) = find(&doc, "parameterList") {
        for p in children(list, "parameter") {
            if let Some(uid) = p.attribute("uniqueID") {
                params.insert(uid, parse_param(p));
            }
        }
    }

    // --- objects ------------------------------------------------------------
    let list = find(&doc, "CANopenObjectList").ok_or_else(|| anyhow!("no CANopenObjectList"))?;
    for o in children(list, "CANopenObject") {
        let index = o
            .attribute("index")
            .and_then(|s| u16::from_str_radix(s, 16).ok())
            .ok_or_else(|| anyhow!("CANopenObject without a valid index"))?;
        let name = o.attribute("name").unwrap_or("").to_string();
        let kind = match o.attribute("objectType").unwrap_or("7") {
            "7" | "2" | "5" | "6" => ObjectKind::Var,
            "8" => ObjectKind::Array,
            "9" => ObjectKind::Record,
            other => bail!("object 0x{index:04X}: unsupported objectType {other}"),
        };
        let empty = Param::default();
        let op = o
            .attribute("uniqueIDRef")
            .and_then(|u| params.get(u))
            .unwrap_or(&empty);

        let make_sub = |sub: u8, n: Node, p: &Param| -> SubObject {
            let attribute_type = n
                .attribute("dataType")
                .and_then(|s| u16::from_str_radix(s, 16).ok())
                .and_then(DataType::from_cia_index);
            // An odd-size or TIME type written as a BITSTRING of little-endian bytes.
            let odd = attribute_type
                .and_then(|t| Some((t, odd_type_size(t)?)))
                .filter(|_| matches!(p.data_type, Some(DataType::OctetString | DataType::Domain)));
            let mut default = if p.default.is_empty() {
                n.attribute("defaultValue").unwrap_or("").to_string()
            } else {
                p.default.clone()
            };
            if let Some((t, size)) = odd {
                let bytes: Option<Vec<i128>> = default
                    .split_whitespace()
                    .map(|b| u8::from_str_radix(b, 16).ok().map(i128::from))
                    .collect();
                if let Some(bytes) = bytes.filter(|b| b.len() == size) {
                    let bits = size * 8;
                    let mut v = bytes.iter().rev().fold(0, |v, b| v << 8 | b);
                    if t.int_range().is_some_and(|(min, _)| min < 0) && v >> (bits - 1) != 0 {
                        v -= 1 << bits;
                    }
                    default = v.to_string();
                }
            }
            let data_type = odd
                .map(|(t, _)| t)
                .or(p.data_type)
                .or(attribute_type)
                .unwrap_or(DataType::U8);
            SubObject {
                sub,
                name: n.attribute("name").unwrap_or("").to_string(),
                // Objects without a parameter carry type/access as attributes.
                data_type,
                access: p
                    .access
                    .or_else(|| {
                        n.attribute("accessType")
                            .and_then(|a| Access::from_short(&a.to_lowercase()))
                    })
                    .unwrap_or(Access::Ro),
                pdo: xdd_pdo(n.attribute("PDOmapping").unwrap_or("no")),
                default,
                min: p.min.clone(),
                max: p.max.clone(),
                description: String::new(),
                save: false,
                string_length_min: p
                    .props
                    .get("CO_stringLengthMin")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0),
                srdo: p
                    .props
                    .get("CO_accessSRDO")
                    .and_then(|v| Srdo::from_short(v))
                    .unwrap_or(Srdo::No),
            }
        };

        let mut obj = Object {
            name,
            kind,
            disabled: op.props.get("CO_disabled").is_some_and(|v| v == "true"),
            callback: false,
            description: op.description.clone(),
            storage_group: op.props.get("CO_storageGroup").cloned().unwrap_or_default(),
            count_label: op.props.get("CO_countLabel").cloned().unwrap_or_default(),
            flags_pdo: op.props.get("CO_flagsPDO").is_some_and(|v| v == "true"),
            obj_flags: 0,
            subs: Vec::new(),
        };

        if kind == ObjectKind::Var {
            obj.subs.push(make_sub(0, o, op));
        } else {
            for s in children(o, "CANopenSubObject") {
                let sub = s
                    .attribute("subIndex")
                    .and_then(|v| u8::from_str_radix(v, 16).ok())
                    .ok_or_else(|| anyhow!("object 0x{index:04X}: bad subIndex"))?;
                let sp = s
                    .attribute("uniqueIDRef")
                    .and_then(|u| params.get(u))
                    .unwrap_or(&empty);
                let mut so = make_sub(sub, s, sp);
                so.description = sp.description.clone();
                obj.subs.push(so);
            }
            obj.subs.sort_by_key(|s| s.sub);
        }
        od.objects.insert(index, obj);
    }
    Ok(od)
}

// --- export -------------------------------------------------------------------

fn type_tag(t: DataType) -> &'static str {
    match t {
        DataType::Boolean => "BOOL",
        DataType::I8 => "SINT",
        DataType::I16 => "INT",
        DataType::I32 => "DINT",
        DataType::I64 => "LINT",
        DataType::U8 => "USINT",
        DataType::U16 => "UINT",
        DataType::U32 => "UDINT",
        DataType::U64 => "ULINT",
        DataType::Real32 => "REAL",
        DataType::Real64 => "LREAL",
        DataType::VisibleString => "STRING",
        DataType::UnicodeString => "WSTRING",
        DataType::OctetString
        | DataType::Domain
        | DataType::I24
        | DataType::I40
        | DataType::I48
        | DataType::I56
        | DataType::U24
        | DataType::U40
        | DataType::U48
        | DataType::U56
        | DataType::TimeOfDay
        | DataType::TimeDifference => "BITSTRING",
    }
}

fn pdo_name(p: PdoMapping) -> &'static str {
    match p {
        PdoMapping::No => "no",
        PdoMapping::Optional => "optional",
        PdoMapping::Tpdo => "TPDO",
        PdoMapping::Rpdo => "RPDO",
    }
}

/// `s` as XML text, or with `attr` as a double-quoted attribute value, in
/// which line breaks and tabs survive only as character references.
fn esc(s: &str, attr: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' if attr => o.push_str("&quot;"),
            '\n' | '\t' if attr => {
                let _ = write!(o, "&#{};", c as u32);
            }
            '\r' => o.push_str("&#13;"),
            c => o.push(c),
        }
    }
    o
}

/// The start of a `parameter`: read access is the default and left out;
/// a description takes the place of the label, which repeats the name.
fn param_start(o: &mut String, uid: &str, access: Access, name: &str, description: &str) {
    let access = match access {
        Access::Ro => "",
        Access::Wo => " access=\"write\"",
        Access::Rw => " access=\"readWrite\"",
        Access::Rwr => " access=\"readWriteInput\"",
        Access::Rww => " access=\"readWriteOutput\"",
        Access::Const => " access=\"const\"",
        Access::No => " access=\"noAccess\"",
    };
    let _ = writeln!(o, "          <q1:parameter uniqueID=\"{uid}\"{access}>");
    if description.is_empty() {
        let _ = writeln!(
            o,
            "            <label lang=\"en\">{}</label>",
            esc(name, false)
        );
    } else {
        let _ = writeln!(
            o,
            "            <description lang=\"en\">{}</description>",
            esc(description, false)
        );
    }
}

fn odd_type_size(t: DataType) -> Option<usize> {
    Some(match t {
        DataType::I24 | DataType::U24 => 3,
        DataType::I40 | DataType::U40 => 5,
        DataType::I48 | DataType::U48 | DataType::TimeOfDay | DataType::TimeDifference => 6,
        DataType::I56 | DataType::U56 => 7,
        _ => return None,
    })
}

/// A value's data type, default and limits.
fn write_value(o: &mut String, s: &SubObject) -> Result<()> {
    let _ = writeln!(o, "            <{} />", type_tag(s.data_type));
    // A BITSTRING with a default reads back as an OCTET_STRING.
    if !s.default.is_empty() && s.data_type != DataType::Domain {
        let value = match odd_type_size(s.data_type) {
            Some(size) => {
                let v = parse_int(&s.default).ok_or_else(|| {
                    anyhow!(
                        "default {:?} can't be written as BITSTRING bytes",
                        s.default
                    )
                })?;
                (0..size)
                    .map(|i| format!("{:02X}", (v >> (i * 8)) as u8))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
            None => s.default.clone(),
        };
        let _ = writeln!(
            o,
            "            <q1:defaultValue value=\"{}\" />",
            esc(&value, true)
        );
    }
    if !s.min.is_empty() || !s.max.is_empty() {
        o.push_str("            <q1:allowedValues>\n              <q1:range>\n");
        for (tag, v) in [("minValue", &s.min), ("maxValue", &s.max)] {
            if !v.is_empty() {
                let _ = writeln!(o, "                <{tag} value=\"{}\" />", esc(v, true));
            }
        }
        o.push_str("              </q1:range>\n            </q1:allowedValues>\n");
    }
    Ok(())
}

fn property(o: &mut String, name: &str, value: &str) {
    if !value.is_empty() {
        let _ = writeln!(
            o,
            "            <q1:property name=\"{name}\" value=\"{}\" />",
            esc(value, true)
        );
    }
}

fn object_properties(o: &mut String, obj: &Object) {
    property(o, "CO_disabled", if obj.disabled { "true" } else { "" });
    property(o, "CO_countLabel", &obj.count_label);
    property(o, "CO_storageGroup", &obj.storage_group);
    property(o, "CO_flagsPDO", if obj.flags_pdo { "true" } else { "" });
}

fn sub_properties(o: &mut String, s: &SubObject) {
    if s.string_length_min > 0 {
        property(o, "CO_stringLengthMin", &s.string_length_min.to_string());
    }
    if s.srdo != Srdo::No {
        property(o, "CO_accessSRDO", s.srdo.short());
    }
}

fn profile_header(o: &mut String, identification: &str, class: &str) {
    let _ = writeln!(
        o,
        "  <ISO15745Profile>
    <ProfileHeader xmlns=\"\">
      <ProfileIdentification>{identification}</ProfileIdentification>
      <ProfileRevision>1.1</ProfileRevision>
      <ProfileName />
      <ProfileSource />
      <ProfileClassID>{class}</ProfileClassID>
      <ISO15745Reference>
        <ISO15745Part>1</ISO15745Part>
        <ISO15745Edition>1</ISO15745Edition>
        <ProfileTechnology>CANopen</ProfileTechnology>
      </ISO15745Reference>
    </ProfileHeader>"
    );
}

/// Where `s` of the object at `index` is, as messages name it.
fn at(index: u16, obj: &Object, s: &SubObject) -> String {
    if obj.kind == ObjectKind::Var {
        format!("0x{index:04X}")
    } else {
        format!("0x{index:04X} sub 0x{:02X}", s.sub)
    }
}

/// What the XDD changes: a DOMAIN's default and ObjFlags aren't kept, and
/// an OCTET_STRING without a default reads back as a DOMAIN.
pub fn warnings(od: &ObjectDictionary) -> Vec<String> {
    let mut warnings = Vec::new();
    for (index, obj) in &od.objects {
        if obj.obj_flags != 0 {
            warnings.push(format!("0x{index:04X}: the XDD doesn't keep ObjFlags"));
        }
        for s in &obj.subs {
            match s.data_type {
                DataType::Domain if !s.default.is_empty() => warnings.push(format!(
                    "{}: the XDD doesn't keep a DOMAIN's default",
                    at(*index, obj, s)
                )),
                DataType::OctetString if s.default.is_empty() => warnings.push(format!(
                    "{}: an OCTET_STRING without a default reads back from the XDD as a DOMAIN",
                    at(*index, obj, s)
                )),
                _ => {}
            }
        }
    }
    warnings
}

/// Fails on a character XML 1.0 can't carry in any text the export writes.
fn check_chars(od: &ObjectDictionary, file_name: &str) -> Result<()> {
    let check = |at: &str, field: &str, v: &str| {
        let bad = |c: &char| {
            matches!(c, '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')
                && !matches!(c, '\t' | '\n' | '\r')
        };
        match v.chars().find(bad) {
            Some(c) => bail!(
                "not exported: {at}: {field} has U+{:04X}, which an XDD can't carry",
                c as u32
            ),
            None => Ok(()),
        }
    };
    let d = &od.device;
    for (field, v) in [
        ("file name", file_name),
        ("created by", &d.created_by),
        ("file version", &d.file_version),
        ("vendor name", &d.vendor_name),
        ("vendor id", &d.vendor_id),
        ("product name", &d.product_name),
        ("product id", &d.product_id),
        ("description", &d.description),
    ] {
        check("device", field, v)?;
    }
    for (index, obj) in &od.objects {
        let o = format!("0x{index:04X}");
        for (field, v) in [
            ("name", &obj.name),
            ("description", &obj.description),
            ("count label", &obj.count_label),
            ("storage group", &obj.storage_group),
        ] {
            check(&o, field, v)?;
        }
        for s in &obj.subs {
            let at = at(*index, obj, s);
            // A VAR's name and description are the object's.
            if obj.kind != ObjectKind::Var {
                check(&at, "name", &s.name)?;
                check(&at, "description", &s.description)?;
            }
            for (field, v) in [("default", &s.default), ("min", &s.min), ("max", &s.max)] {
                check(&at, field, v)?;
            }
        }
    }
    Ok(())
}

/// The XDD of `od`, every object included, disabled ones marked so;
/// `file_name` goes into the file. The project's creation time stands in
/// for the modification time too, so an unchanged project exports
/// identically.
pub fn generate(od: &ObjectDictionary, file_name: &str) -> Result<String> {
    check_chars(od, file_name)?;
    let d = &od.device;
    // No time zone: the project's time doesn't say which one it is in.
    let (date, time) = match split_timestamp(&d.created) {
        Some((y, m, day, h, min, s)) => (
            format!("{y:04}-{m:02}-{day:02}"),
            format!("{h:02}:{min:02}:{s:02}"),
        ),
        None => ("2000-01-01".into(), "00:00:00".into()),
    };
    let body = format!(
        "formatName=\"CANopen\" formatVersion=\"1.0\" fileName=\"{}\" fileCreator=\"{}\" \
         fileCreationDate=\"{date}\" fileCreationTime=\"{time}\" fileModifiedBy=\"\" \
         fileModificationDate=\"{date}\" fileModificationTime=\"{time}\" fileVersion=\"{}\" \
         supportedLanguages=\"en\" xmlns=\"\"",
        esc(file_name, true),
        esc(&d.created_by, true),
        esc(&d.file_version, true)
    );
    let mut o = String::new();
    o.push_str(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<!--File is generated by Dictator, URL: https://github.com/golovinengineer/canopen-dictator-->
<!--File includes additional custom properties for CANopenNode, CANopen protocol stack, URL: https://github.com/CANopenNode/CANopenNode-->
<ISO15745ProfileContainer xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns=\"http://www.canopen.org/xml/1.1\">\n",
    );

    // --- device profile ----------------------------------------------------
    profile_header(&mut o, "CANopen device profile", "Device");
    let _ = writeln!(
        o,
        "    <ProfileBody xmlns:q1=\"http://www.canopen.org/xml/1.1\" \
         xsi:type=\"q1:ProfileBody_Device_CANopen\" {body}>\n      <q1:DeviceIdentity>"
    );
    for (tag, v) in [
        ("vendorName", &d.vendor_name),
        ("vendorID", &d.vendor_id),
        ("productName", &d.product_name),
        ("productID", &d.product_id),
    ] {
        let _ = writeln!(o, "        <q1:{tag}>{}</q1:{tag}>", esc(v, false));
    }
    if !d.description.is_empty() {
        let _ = writeln!(
            o,
            "        <q1:productText>\n          <description lang=\"en\">{}</description>\n        </q1:productText>",
            esc(&d.description, false)
        );
    }
    // The project keeps no versions; CANopenEditor always writes the three.
    for v in ["SW", "FW", "HW"] {
        let _ = writeln!(o, "        <q1:version versionType=\"{v}\" />");
    }
    o.push_str(
        "      </q1:DeviceIdentity>
      <q1:DeviceFunction>
        <q1:capabilities>
          <q1:characteristicsList>
            <q1:characteristic>
              <q1:characteristicName>
                <label lang=\"en\">SW library</label>
              </q1:characteristicName>
              <q1:characteristicContent>
                <label lang=\"en\">libedssharp</label>
              </q1:characteristicContent>
              <q1:characteristicContent>
                <label lang=\"en\">CANopenNode</label>
              </q1:characteristicContent>
            </q1:characteristic>
          </q1:characteristicsList>
        </q1:capabilities>
      </q1:DeviceFunction>
      <q1:ApplicationProcess>
        <q1:dataTypeList>\n",
    );
    // ARRAYs first, then RECORDs, as CANopenEditor orders them.
    for (index, obj) in od
        .objects
        .iter()
        .filter(|(_, o)| o.kind == ObjectKind::Array)
    {
        let element = obj.subs.iter().find(|s| s.sub > 0).or(obj.subs.first());
        let _ = writeln!(
            o,
            "          <q1:array name=\"{}\" uniqueID=\"UID_ARR_{index:04X}\">
            <q1:subrange lowerLimit=\"0\" upperLimit=\"{}\" />
            <{} />
          </q1:array>",
            esc(&obj.name, true),
            obj.max_sub(),
            type_tag(element.map_or(DataType::U8, |s| s.data_type))
        );
    }
    for (index, obj) in od
        .objects
        .iter()
        .filter(|(_, o)| o.kind == ObjectKind::Record)
    {
        let _ = writeln!(
            o,
            "          <q1:struct name=\"{}\" uniqueID=\"UID_REC_{index:04X}\">",
            esc(&obj.name, true)
        );
        for s in &obj.subs {
            let _ = writeln!(
                o,
                "            <q1:varDeclaration name=\"{}\" uniqueID=\"UID_RECSUB_{index:04X}{:02X}\">
              <{} />
            </q1:varDeclaration>",
                esc(&s.name, true),
                s.sub,
                type_tag(s.data_type)
            );
        }
        let _ = writeln!(o, "          </q1:struct>");
    }
    let _ = writeln!(o, "        </q1:dataTypeList>\n        <q1:parameterList>");
    for (index, obj) in &od.objects {
        let uid = format!("UID_OBJ_{index:04X}");
        if obj.kind == ObjectKind::Var {
            let Some(s) = obj.subs.first() else { continue };
            param_start(&mut o, &uid, s.access, &obj.name, &obj.description);
            write_value(&mut o, s)
                .with_context(|| format!("not exported: {}", at(*index, obj, s)))?;
            object_properties(&mut o, obj);
            sub_properties(&mut o, s);
            let _ = writeln!(o, "          </q1:parameter>");
            continue;
        }
        let kind = if obj.kind == ObjectKind::Array {
            "ARR"
        } else {
            "REC"
        };
        // An ARRAY or RECORD itself has no access: read, the default.
        param_start(&mut o, &uid, Access::Ro, &obj.name, &obj.description);
        let _ = writeln!(
            o,
            "            <q1:dataTypeIDRef uniqueIDRef=\"UID_{kind}_{index:04X}\" />"
        );
        object_properties(&mut o, obj);
        let _ = writeln!(o, "          </q1:parameter>");
        for s in &obj.subs {
            let uid = format!("UID_SUB_{index:04X}{:02X}", s.sub);
            param_start(&mut o, &uid, s.access, &s.name, &s.description);
            write_value(&mut o, s)
                .with_context(|| format!("not exported: {}", at(*index, obj, s)))?;
            sub_properties(&mut o, s);
            let _ = writeln!(o, "          </q1:parameter>");
        }
    }
    o.push_str(
        "        </q1:parameterList>
      </q1:ApplicationProcess>
    </ProfileBody>
  </ISO15745Profile>\n",
    );

    // --- communication network profile ---------------------------------------
    profile_header(
        &mut o,
        "CANopen communication network profile",
        "CommunicationNetwork",
    );
    let _ = writeln!(
        o,
        "    <ProfileBody xmlns:q2=\"http://www.canopen.org/xml/1.1\" \
         xsi:type=\"q2:ProfileBody_CommunicationNetwork_CANopen\" {body}>
      <ApplicationLayers>
        <q2:CANopenObjectList>"
    );
    for (index, obj) in &od.objects {
        let name = esc(&obj.name, true);
        if obj.kind == ObjectKind::Var {
            let pdo = obj.subs.first().map_or(PdoMapping::No, |s| s.pdo);
            let data_type = obj
                .subs
                .first()
                .filter(|s| odd_type_size(s.data_type).is_some())
                .map(|s| format!(" dataType=\"{:04X}\"", s.data_type.cia_index()))
                .unwrap_or_default();
            let _ = writeln!(
                o,
                "          <CANopenObject index=\"{index:04X}\" name=\"{name}\" objectType=\"7\" \
                 PDOmapping=\"{}\"{data_type} uniqueIDRef=\"UID_OBJ_{index:04X}\" />",
                pdo_name(pdo)
            );
            continue;
        }
        let _ = writeln!(
            o,
            "          <CANopenObject index=\"{index:04X}\" name=\"{name}\" objectType=\"{}\" \
             uniqueIDRef=\"UID_OBJ_{index:04X}\" subNumber=\"{}\">",
            obj.kind.code(),
            obj.subs.len()
        );
        for s in &obj.subs {
            let data_type = odd_type_size(s.data_type)
                .map(|_| format!(" dataType=\"{:04X}\"", s.data_type.cia_index()))
                .unwrap_or_default();
            let _ = writeln!(
                o,
                "            <CANopenSubObject subIndex=\"{:02X}\" name=\"{}\" objectType=\"7\" \
                 PDOmapping=\"{}\"{data_type} uniqueIDRef=\"UID_SUB_{index:04X}{:02X}\" />",
                s.sub,
                esc(&s.name, true),
                pdo_name(s.pdo),
                s.sub
            );
        }
        let _ = writeln!(o, "          </CANopenObject>");
    }
    let _ = writeln!(o, "        </q2:CANopenObjectList>\n        <dummyUsage>");
    for i in 1..=7 {
        let on = d.dummy_usage.contains(&i) as u8;
        let _ = writeln!(o, "          <dummy entry=\"Dummy{i:04}={on}\" />");
    }
    let _ = writeln!(
        o,
        "        </dummyUsage>
      </ApplicationLayers>
      <TransportLayers>
        <PhysicalLayer>
          <baudRate>"
    );
    for b in &d.baud_rates {
        let _ = writeln!(o, "            <supportedBaudRate value=\"{b} Kbps\" />");
    }
    let _ = write!(
        o,
        "          </baudRate>
        </PhysicalLayer>
      </TransportLayers>
      <NetworkManagement>
        <CANopenGeneralFeatures granularity=\"{}\" nrOfRxPDO=\"{}\" nrOfTxPDO=\"{}\"{}{} />
        <CANopenMasterFeatures{}{} />
      </NetworkManagement>
    </ProfileBody>
  </ISO15745Profile>
</ISO15745ProfileContainer>
",
        d.granularity,
        d.rpdo_count,
        d.tpdo_count,
        if d.boot_up_slave {
            " bootUpSlave=\"true\""
        } else {
            ""
        },
        if d.lss_slave {
            " layerSettingServiceSlave=\"true\""
        } else {
            ""
        },
        if d.boot_up_master {
            " bootUpMaster=\"true\""
        } else {
            ""
        },
        if d.lss_master {
            " layerSettingServiceMaster=\"true\""
        } else {
            ""
        }
    );
    Ok(o)
}
