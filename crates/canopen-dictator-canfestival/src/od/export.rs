// SPDX-License-Identifier: LGPL-2.1-or-later
// Part of the Rust port of CanFestival objdictgen; see lib.rs for copyright.

//! Project -> `.od` ([`ObjectDictionary`] -> `node.Node`).
//!
//! Follows `eds_utils.py: GenerateNode`, i.e. what objdictedit stored after
//! importing the EDS of the project:
//! - indexes in the DS-301 table, the project's device profile or DS-302
//!   get a value only, no mapping entry;
//! - other VARs get a `struct = 1` user mapping, other ARRAY/RECORDs a
//!   `struct = 3` one (named sub-entries, CanFestival makes no difference
//!   between the two) with sub 0 `Number of Entries` and `Compatibility
//!   Entry` for missing subindexes;
//! - values are typed as `VerifyValue` does: bool for BOOLEAN, float for
//!   REAL, `"$NODEID+x"` formulas as quoted strings;
//! - missing values take the table default (`"$NODEID+0x600"`, the PDO
//!   COB-ID formula) or the default of the type;
//! - limits become user value-range types (0xA0 on, as objdictedit's Add
//!   User Type makes them) of the subindexes of user-mapped objects.
//!
//! The project keeps more than an `.od` can hold: limits of objects in those
//! tables (their types come from the table), `rwr`/`rww`, the
//! TPDO/RPDO distinction, storage group, count label, device information
//! other than name and description, and disabled objects (left out) are not
//! written. Nor is the Add menu objdictedit has for DS-404 and DS-406
//! (`SpecificMenu`).

use anyhow::{Result, anyhow, bail};

use super::pickle::{Py, write_pickle};
use crate::ds301::{self, Default as TableDefault, EntryInfo, SubInfo};
use crate::node::{Value as CfValue, value_range};
use canopen_dictator_core::model::*;

/// The `.od` file for `od`.
pub fn generate(od: &ObjectDictionary) -> Result<String> {
    Ok(write_pickle(&to_node(od)?))
}

fn s(text: &str) -> Py {
    Py::Str(text.to_string())
}

pub(crate) fn type_default(t: DataType) -> Py {
    match t {
        DataType::Boolean => Py::Bool(false),
        DataType::Real32 | DataType::Real64 => Py::Float("0.0".into()),
        DataType::VisibleString
        | DataType::OctetString
        | DataType::UnicodeString
        | DataType::Domain => s(""),
        _ => Py::Int(0),
    }
}

/// The `default` of a DS-301 table sub-entry, as node.py writes it.
pub(crate) fn table_default(d: TableDefault, t: DataType) -> Py {
    match d {
        TableDefault::Type => type_default(t),
        TableDefault::NodeId(offset) => Py::Str(format!("\"$NODEID+0x{offset:X}\"")),
        TableDefault::RpdoCobId => s("{True:\"$NODEID+0x%X00\"%(base+2),False:0x80000000}[base<4]"),
        TableDefault::TpdoCobId => s("{True:\"$NODEID+0x%X80\"%(base+1),False:0x80000000}[base<4]"),
    }
}

/// The value of a project default, typed like `eds_utils.py: VerifyValue`.
/// `None` when the project gives none.
fn value(text: &str, t: DataType, ctx: &str) -> Result<Option<Py>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let trimmed = text.trim();
    let upper = trimmed.to_ascii_uppercase();
    let int = || -> Result<i128> {
        match upper.as_str() {
            "TRUE" => Ok(1),
            "FALSE" => Ok(0),
            _ => {
                parse_int(trimmed).ok_or_else(|| anyhow!("{ctx}: default {text:?} is not a number"))
            }
        }
    };
    Ok(Some(match t {
        DataType::VisibleString
        | DataType::OctetString
        | DataType::UnicodeString
        | DataType::Domain => s(text),
        DataType::Real32 | DataType::Real64 => {
            let f: f64 = trimmed.parse().or_else(|_| int().map(|i| i as f64))?;
            Py::Float(format!("{f:?}"))
        }
        DataType::Boolean => Py::Bool(int()? != 0),
        _ if upper.starts_with("$NODEID") => Py::Str(format!("\"{trimmed}\"")),
        _ => Py::Int(int()?),
    }))
}

/// A value-range limit as objdictedit stores it: an int (its dialog only
/// takes ints), a float only for a real that isn't a whole number.
fn range_limit(v: CfValue) -> Py {
    match v {
        CfValue::Int(i) => Py::Int(i),
        CfValue::Real(f) if f.fract() == 0.0 && f.abs() < 1e15 => Py::Int(f as i128),
        CfValue::Real(f) => Py::Float(format!("{f:?}")),
        CfValue::Str(_) => unreachable!("range limits are numeric"),
    }
}

fn table_type(ty: u16, ctx: &str) -> Result<DataType> {
    DataType::from_cia_index(ty)
        .ok_or_else(|| anyhow!("{ctx}: CanFestival data type 0x{ty:04X} is not supported"))
}

pub(crate) fn sub_def(name: &str, t: DataType, access: Access, pdo: bool) -> Py {
    sub_def_type(name, t.cia_index(), access, pdo)
}

pub(crate) fn sub_def_type(name: &str, t: u16, access: Access, pdo: bool) -> Py {
    let access = match access {
        Access::Ro => "ro",
        Access::Wo => "wo",
        Access::Rw | Access::Rwr | Access::Rww => "rw",
        Access::Const => "const",
        Access::No => unreachable!("no-access objects were filtered before CanFestival export"),
    };
    Py::Dict(vec![
        (s("name"), s(name)),
        (s("type"), Py::Int(t as i128)),
        (s("access"), s(access)),
        (s("pdo"), Py::Bool(pdo)),
    ])
}

/// The `node.Node` object for `od`.
pub fn to_node(od: &ObjectDictionary) -> Result<Py> {
    let (od, _) = od.without_no_access()?;
    let cf = &od.canfestival;
    let mut dictionary = Vec::new();
    let mut user_mapping = Vec::new();
    // `AddUserTypeToCurrent`: value-range types from 0xA0, in order of first use.
    let mut ranges: Vec<(DataType, Py, Py)> = Vec::new();
    let mut params = Vec::new();

    for (index, obj) in od.enabled() {
        let ctx = format!("object 0x{index:04X}");
        let is_list = obj.kind != ObjectKind::Var;
        let table = ds301::lookup(cf, index);
        if let Some(t) = table {
            let table_is_list = t.structure & ds301::OD_MULTIPLE_SUBINDEXES != 0;
            if table_is_list != is_list {
                bail!(
                    "{ctx}: is a {} in the project but CanFestival defines \"{}\" as {}",
                    obj.kind.short(),
                    ds301::entry_name(t, index),
                    if table_is_list {
                        "an array/record"
                    } else {
                        "a var"
                    }
                );
            }
        }

        // The project's default, else `GetDefaultValue`: the table's, or the
        // default of the type.
        let value_of = |sub: u8| -> Result<Py> {
            let sctx = format!("{ctx} sub 0x{sub:02X}");
            let so = obj.sub(sub);
            let (t, default) = match table {
                Some(t) => {
                    let si = ds301::sub_info(t, sub).ok_or_else(|| {
                        anyhow!(
                            "{sctx}: CanFestival's \"{}\" has no such subindex",
                            ds301::entry_name(t, index)
                        )
                    })?;
                    (table_type(si.ty, &sctx)?, si.default)
                }
                None => (so.map_or(DataType::U8, |s| s.data_type), TableDefault::Type),
            };
            let given = so.map(|s| value(&s.default, t, &sctx)).transpose()?;
            Ok(given.flatten().unwrap_or_else(|| table_default(default, t)))
        };

        // A user mapping's type: a value-range type for a sub with limits.
        let mut range_type = |so: &SubObject| -> Result<u16> {
            let sctx = format!("{ctx} sub 0x{:02X}", so.sub);
            let Some((lo, hi)) = value_range(so, so.data_type, cf.node_id, &sctx)? else {
                return Ok(so.data_type.cia_index());
            };
            let range = (so.data_type, range_limit(lo), range_limit(hi));
            let k = match ranges.iter().position(|r| *r == range) {
                Some(k) => k,
                None => {
                    ranges.push(range);
                    ranges.len() - 1
                }
            };
            if k >= 0x60 {
                bail!("CanFestival has room for 96 value-range types (0xA0-0xFF), not more");
            }
            Ok(0xA0 + k as u16)
        };
        // objdictedit's `buffer_size` param: CO_stringLengthMin of a string, as text.
        let buffer_size = |so: &SubObject| {
            let string = matches!(
                so.data_type,
                DataType::VisibleString | DataType::OctetString
            );
            (string && so.string_length_min > 0)
                .then(|| (s("buffer_size"), s(&so.string_length_min.to_string())))
        };
        let mut index_params = Vec::new();
        if obj.callback {
            index_params.push((s("callback"), Py::Bool(true)));
        }
        if !obj.description.is_empty() {
            index_params.push((s("comment"), s(&obj.description)));
        }

        if is_list {
            let max_sub = obj.max_sub();
            dictionary.push((
                Py::Int(index as i128),
                Py::List((1..=max_sub).map(value_of).collect::<Result<_>>()?),
            ));
            if table.is_none() {
                let mut values = vec![sub_def(
                    "Number of Entries",
                    DataType::U8,
                    Access::Ro,
                    false,
                )];
                for sub in 1..=max_sub {
                    values.push(match obj.sub(sub) {
                        Some(so) => sub_def_type(
                            &so.name,
                            range_type(so)?,
                            so.access,
                            so.pdo != PdoMapping::No,
                        ),
                        None => sub_def("Compatibility Entry", DataType::U8, Access::Rw, false),
                    });
                }
                user_mapping.push((Py::Int(index as i128), mapping_entry(&obj.name, 3, values)));
            }
            for so in &obj.subs {
                let mut p = Vec::new();
                if so.save {
                    p.push((s("save"), Py::Bool(true)));
                }
                if !so.description.is_empty() {
                    p.push((s("comment"), s(&so.description)));
                }
                p.extend(buffer_size(so));
                if !p.is_empty() {
                    index_params.push((Py::Int(so.sub as i128), Py::Dict(p)));
                }
            }
        } else {
            let so = obj
                .sub(0)
                .ok_or_else(|| anyhow!("{ctx}: VAR without sub 0"))?;
            dictionary.push((Py::Int(index as i128), value_of(0)?));
            if table.is_none() {
                let def = sub_def_type(
                    &obj.name,
                    range_type(so)?,
                    so.access,
                    so.pdo != PdoMapping::No,
                );
                user_mapping.push((
                    Py::Int(index as i128),
                    mapping_entry(&obj.name, 1, vec![def]),
                ));
            }
            if so.save {
                index_params.push((s("save"), Py::Bool(true)));
            }
            index_params.extend(buffer_size(so));
        }
        if !index_params.is_empty() {
            params.push((Py::Int(index as i128), Py::Dict(index_params)));
        }
    }

    for (k, (t, lo, hi)) in ranges.into_iter().enumerate() {
        let index = Py::Int(0xA0 + k as i128);
        // The name truncates like Python's `%d`.
        let whole = |v: &Py| match v {
            Py::Float(f) => f.parse::<f64>().unwrap_or_default() as i128,
            v => v.as_int().unwrap_or_default(),
        };
        let name = format!("{}[{}-{}]", t.cia_name(), whole(&lo), whole(&hi));
        let size = match t.int_range() {
            Some((min, max)) => (max - min + 1).ilog2().into(),
            None if t == DataType::Real32 => 32,
            None => 64,
        };
        let values = vec![
            sub_def("Number of Entries", DataType::U8, Access::Ro, false),
            sub_def("Type", DataType::U8, Access::Ro, false),
            sub_def("Minimum Value", t, Access::Ro, false),
            sub_def("Maximum Value", t, Access::Ro, false),
        ];
        let Py::Dict(mut entry) = mapping_entry(&name, 3, values) else {
            unreachable!()
        };
        entry.push((s("size"), Py::Int(size)));
        entry.push((s("default"), type_default(t)));
        user_mapping.push((index.clone(), Py::Dict(entry)));
        let ty = Py::Int(t.cia_index().into());
        dictionary.insert(k, (index, Py::List(vec![ty, lo, hi])));
    }

    let profile_name = match cf.profile.as_str() {
        "" => "DS-301",
        name => name,
    };
    let mut attrs = vec![
        ("Profile".to_string(), table_py(ds301::profile(&cf.profile))),
        ("Description".to_string(), s(&od.device.description)),
        ("Dictionary".to_string(), Py::Dict(dictionary)),
        ("SpecificMenu".to_string(), Py::List(Vec::new())),
        ("ParamsDictionary".to_string(), Py::Dict(params)),
        ("UserMapping".to_string(), Py::Dict(user_mapping)),
        ("DS302".to_string(), table_py(ds301::ds302(cf.ds302))),
        ("ProfileName".to_string(), s(profile_name)),
        ("Type".to_string(), s(cf.node_type.short())),
        ("ID".to_string(), Py::Int(cf.node_id as i128)),
        ("Name".to_string(), s(&cf.node_name)),
    ];
    // A class attribute in node.py; only stored when changed.
    if cf.default_string_size != CfSettings::default().default_string_size {
        attrs.push((
            "DefaultStringSize".to_string(),
            Py::Int(cf.default_string_size as i128),
        ));
    }
    Ok(Py::Object {
        module: "node".into(),
        class: "Node".into(),
        attrs,
    })
}

/// A profile's `Mapping`, as its `.prf` file defines it.
pub(crate) fn table_py(table: &[EntryInfo]) -> Py {
    let int = |i: u32| Py::Int(i.into());
    let sub = |i: &SubInfo| {
        let mut sub = vec![
            (s("name"), s(i.name)),
            (s("type"), int(i.ty.into())),
            (s("access"), s(i.access)),
            (s("pdo"), Py::Bool(i.pdo)),
        ];
        sub.extend(i.nbmax.map(|n| (s("nbmax"), int(n))));
        Py::Dict(sub)
    };
    let entry = |e: &EntryInfo| {
        let mut entry = vec![
            (s("name"), s(e.name)),
            (s("struct"), int(e.structure.into())),
            (s("need"), Py::Bool(e.need)),
            (s("values"), Py::List(e.subs.iter().map(sub).collect())),
        ];
        if e.structure & ds301::OD_IDENTICAL_INDEXES != 0 {
            entry.push((s("incr"), int(e.incr.into())));
            entry.push((s("nbmax"), int(e.nbmax)));
        }
        (int(e.index.into()), Py::Dict(entry))
    };
    Py::Dict(table.iter().map(entry).collect())
}

/// `AddMappingEntry` result: `{name, struct, need, values}`.
pub(crate) fn mapping_entry(name: &str, structure: u8, values: Vec<Py>) -> Py {
    Py::Dict(vec![
        (s("name"), s(name)),
        (s("struct"), Py::Int(structure as i128)),
        (s("need"), Py::Bool(false)),
        (s("values"), Py::List(values)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_typed_like_verify_value() {
        let v = |t: &str, ty| value(t, ty, "").unwrap();
        assert_eq!(v("", DataType::U32), None);
        assert_eq!(v("0x180", DataType::U32), Some(Py::Int(0x180)));
        assert_eq!(v("010", DataType::U8), Some(Py::Int(10)));
        assert_eq!(v("-3", DataType::I16), Some(Py::Int(-3)));
        assert_eq!(v("1", DataType::Boolean), Some(Py::Bool(true)));
        assert_eq!(v("2.5", DataType::Real32), Some(Py::Float("2.5".into())));
        assert_eq!(
            v("$NODEID+0x180", DataType::U32),
            Some(s("\"$NODEID+0x180\""))
        );
        assert_eq!(v("0x10", DataType::VisibleString), Some(s("0x10")));
        assert!(value("abc", DataType::U8, "").is_err());
    }
}
