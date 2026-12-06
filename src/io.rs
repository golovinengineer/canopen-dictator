// SPDX-License-Identifier: MIT OR Apache-2.0

//! File-level operations shared by the GUI, the terminal UI and the command line.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use canopen_dictator_canfestival as canfestival;
use canopen_dictator_canopennode::{gen_c as canopennode, xdd};
use canopen_dictator_core::model::ObjectDictionary;
#[cfg(any(feature = "gui", feature = "tui"))]
use canopen_dictator_core::model::Stack;
use canopen_dictator_core::{eds, export, project};

/// File extensions (lowercase) that are imported rather than opened.
pub const IMPORT_EXTENSIONS: [&str; 6] = ["xdd", "xdc", "xpd", "eds", "od", "dcf"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportTarget {
    C,
    Od,
    Dcf,
    Eds,
    CiaDcf,
    Markdown,
    Xdd,
}

impl ExportTarget {
    #[cfg(any(feature = "gui", feature = "tui"))]
    pub fn label(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::Od => "CanFestival .od",
            Self::Dcf => "CanFestival .dcf",
            Self::Eds => "EDS",
            Self::CiaDcf => "DCF (CiA 306)",
            Self::Markdown => "Markdown",
            Self::Xdd => "XDD",
        }
    }

    #[cfg(any(feature = "gui", feature = "tui"))]
    pub fn slot(self, setup: &mut canopen_dictator_core::model::ExportSetup) -> &mut String {
        match self {
            Self::C => &mut setup.c,
            Self::Od => &mut setup.od,
            Self::Dcf => &mut setup.dcf,
            Self::Eds => &mut setup.eds,
            Self::CiaDcf => &mut setup.cia_dcf,
            Self::Markdown => &mut setup.md,
            Self::Xdd => &mut setup.xdd,
        }
    }

    pub fn option(self) -> &'static str {
        match self {
            Self::C => "--c",
            Self::Od => "--od",
            Self::Dcf => "--dcf",
            Self::Eds => "--eds",
            Self::CiaDcf => "--cia-dcf",
            Self::Markdown => "--md",
            Self::Xdd => "--xdd",
        }
    }
}

/// Resolve stored targets relative to the project, preserving absolute paths.
pub fn export_targets(
    od: &ObjectDictionary,
    project_path: Option<&Path>,
) -> Vec<(ExportTarget, PathBuf)> {
    let base = project_path
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new(""));
    [
        (ExportTarget::C, &od.export.c),
        (ExportTarget::Od, &od.export.od),
        (ExportTarget::Dcf, &od.export.dcf),
        (ExportTarget::Eds, &od.export.eds),
        (ExportTarget::CiaDcf, &od.export.cia_dcf),
        (ExportTarget::Markdown, &od.export.md),
        (ExportTarget::Xdd, &od.export.xdd),
    ]
    .into_iter()
    .filter(|(_, path)| !path.is_empty())
    .map(|(kind, path)| (kind, base.join(path)))
    .collect()
}

/// Store a target below the project directory relatively; otherwise keep it absolute.
#[cfg(any(feature = "gui", feature = "tui"))]
pub fn stored_export_path(project_path: Option<&Path>, path: &Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let base = project_path.and_then(|p| std::path::absolute(p).ok());
    let stored = base
        .as_deref()
        .and_then(Path::parent)
        .and_then(|dir| absolute.strip_prefix(dir).ok())
        .unwrap_or(&absolute);
    let s = stored.to_string_lossy();
    if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s.into_owned()
    }
}

#[cfg(any(feature = "gui", feature = "tui"))]
pub fn remember_export(
    ed: &mut canopen_dictator_core::editor::Editor,
    target: ExportTarget,
    path: &Path,
    stack: Option<Stack>,
) {
    *target.slot(&mut ed.od.export) = stored_export_path(ed.path.as_deref(), path);
    if stack.is_some() {
        ed.od.export.stack = stack;
    }
}

#[cfg(any(feature = "gui", feature = "tui"))]
pub fn export_target(
    kind: ExportTarget,
    od: &ObjectDictionary,
    path: &Path,
    project_name: &str,
) -> Result<()> {
    match kind {
        ExportTarget::C => match od.export.stack.unwrap_or(Stack::CoStack) {
            Stack::CoStack => export_c(od, path),
            Stack::CanopenNode => export_canopennode(od, path, canopennode::DEFAULT_NAME),
            Stack::Canfestival => export_c_upstream(od, path),
        },
        ExportTarget::Od => export_od(od, path),
        ExportTarget::Dcf => export_dcf(od, path),
        ExportTarget::Eds => export_eds(od, path),
        ExportTarget::CiaDcf => export_cia_dcf(od, path),
        ExportTarget::Markdown => export_markdown(od, path, project_name),
        ExportTarget::Xdd => export_xdd(od, path),
    }
}

#[cfg(any(feature = "gui", feature = "tui"))]
pub fn export_all(
    od: &ObjectDictionary,
    project_path: Option<&Path>,
    project_name: &str,
) -> Result<(usize, Vec<String>)> {
    let targets = export_targets(od, project_path);
    if targets.is_empty() {
        return Ok((0, Vec::new()));
    }
    let mut warnings = Vec::new();
    for (kind, path) in &targets {
        export_target(*kind, od, path, project_name)?;
        for w in export_warnings(od, *kind, od.export.stack) {
            if !warnings.contains(&w) {
                warnings.push(w);
            }
        }
    }
    Ok((targets.len(), warnings))
}

/// What exporting `od` as `kind` (C for `stack`, co_stack if `None`) can't
/// carry or reports; the export itself refuses what it can't write at all.
#[cfg(any(feature = "gui", feature = "tui"))]
pub fn export_warnings(
    od: &ObjectDictionary,
    kind: ExportTarget,
    stack: Option<Stack>,
) -> Vec<String> {
    match (kind, stack) {
        (ExportTarget::C, Some(Stack::CanopenNode)) => {
            canopen_dictator_canopennode::defaults::check(od)
        }
        (ExportTarget::Xdd, _) => xdd::warnings(od),
        (ExportTarget::Markdown, _) => Vec::new(),
        _ => od.without_no_access().map(|(_, w)| w).unwrap_or_default(),
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

/// XDD, EDS or CanFestival `.od`/`.dcf`: becomes a new, unsaved project.
pub fn is_import(path: &Path) -> bool {
    IMPORT_EXTENSIONS.contains(&extension(path).as_str())
}

/// Open a native project (`toml`) or import an XDD / EDS / `.od` / `.dcf`
/// (`xdd`, `eds`, `od`, `dcf`): `format` if given (`--format`), else by file extension.
/// Also returns warnings: what an import could not carry over, and the
/// values that won't export (see [`ObjectDictionary::value_problems`]).
/// Those values are kept, so they can be fixed in the editor.
pub fn open(path: &Path, format: Option<&str>) -> Result<(ObjectDictionary, Vec<String>)> {
    let format = format.unwrap_or_else(|| match extension(path).as_str() {
        "od" => "od",
        // Without CanFestival sections it is a CiA 306 DCF: an EDS with values.
        "dcf"
            if std::fs::read(path).is_ok_and(|b| {
                eds::sections(&String::from_utf8_lossy(&b))
                    .keys()
                    .any(|k| k.starts_with("canfestival"))
            }) =>
        {
            "dcf"
        }
        "dcf" => "eds",
        "xdd" | "xdc" | "xpd" => "xdd",
        "eds" => "eds",
        _ => "toml",
    });
    let (od, mut warnings) = match format {
        "od" => canfestival::od::load(path).map(|i| (i.od, i.warnings))?,
        "dcf" => canfestival::dcf::load(path).map(|i| (i.od, i.warnings))?,
        "xdd" => (xdd::load(path)?, Vec::new()),
        "eds" => (eds::load(path)?, Vec::new()),
        "toml" => (project::load(path)?, Vec::new()),
        other => bail!("unknown format {other} (supported: toml, xdd, od, dcf, eds)"),
    };
    warnings.extend(
        od.value_problems()
            .into_iter()
            .map(|p| format!("{p}; fix it before exporting")),
    );
    Ok((od, warnings))
}

/// Refuse to export values the exporters would write wrongly, such as a
/// default of 300 for an UNSIGNED8 (C would truncate it, EDS would carry
/// it as is).
pub fn check_values(od: &ObjectDictionary) -> Result<()> {
    let problems = od.value_problems();
    match problems.len() {
        0 => Ok(()),
        1 => bail!("not exported: {}", problems[0]),
        n => bail!(
            "not exported, {n} values don't fit their type: {}",
            problems.join("; ")
        ),
    }
}

fn file_name(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("{} has no file name", path.display()))
}

/// Create the directories `path` will be written into, if missing (CI jobs
/// export into a fresh `generated/`).
pub fn create_parent(path: &Path) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    Ok(())
}

thread_local! {
    /// Set by [`check_writes`]: the files whose content would change.
    static STALE: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
}

/// Run `exports` writing nothing, and return the files they would change
/// (a missing file counts as changed).
pub fn check_writes(exports: impl FnOnce() -> Result<()>) -> Result<Vec<PathBuf>> {
    STALE.set(Some(Vec::new()));
    let result = exports();
    let stale = STALE.take().unwrap_or_default();
    result.map(|()| stale)
}

/// Write an export, creating missing parent directories.
fn write(path: &Path, text: String) -> Result<()> {
    let checked = STALE.with_borrow_mut(|stale| {
        stale.as_mut().map(|stale| {
            if std::fs::read(path).ok().as_deref() != Some(text.as_bytes()) {
                stale.push(path.to_path_buf());
            }
        })
    });
    if checked.is_some() {
        return Ok(());
    }
    create_parent(path)?;
    std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

/// Write `<path>` and the matching `.h` next to it.
pub fn export_c(od: &ObjectDictionary, path: &Path) -> Result<()> {
    check_values(od)?;
    let header = path.with_extension("h");
    let (c, h) = canfestival::gen_c::generate(od, &file_name(&header)?)?;
    write(path, c)?;
    write(&header, h)
}

/// Upstream CanFestival `<path>` and the matching `.h` next to it.
pub fn export_c_upstream(od: &ObjectDictionary, path: &Path) -> Result<()> {
    check_values(od)?;
    let header = path.with_extension("h");
    let (c, h) = canfestival::gen_c::generate_upstream(od, &file_name(&header)?)?;
    write(path, c)?;
    write(&header, h)
}

/// CANopenNode v4 `<path>` and the matching `.h` next to it, for the
/// object dictionary `name` (`OD` unless several are linked together).
pub fn export_canopennode(od: &ObjectDictionary, path: &Path, name: &str) -> Result<()> {
    check_values(od)?;
    let header = path.with_extension("h");
    let (c, h) = canopennode::generate(od, name, &file_name(&header)?)?;
    write(path, c)?;
    write(&header, h)
}

/// CanFestival `.od` project, for objdictedit.
pub fn export_od(od: &ObjectDictionary, path: &Path) -> Result<()> {
    check_values(od)?;
    write(path, canfestival::od::generate(od)?)
}

pub fn export_dcf(od: &ObjectDictionary, path: &Path) -> Result<()> {
    check_values(od)?;
    write(path, canfestival::dcf::generate(od, &file_name(path)?)?)
}

pub fn export_eds(od: &ObjectDictionary, path: &Path) -> Result<()> {
    check_values(od)?;
    write(path, export::eds::generate(od, &file_name(path)?)?)
}

pub fn export_cia_dcf(od: &ObjectDictionary, path: &Path) -> Result<()> {
    check_values(od)?;
    write(path, export::eds::generate_dcf(od, &file_name(path)?)?)
}

/// CANopenEditor XDD, disabled objects included.
pub fn export_xdd(od: &ObjectDictionary, path: &Path) -> Result<()> {
    check_values(od)?;
    write(path, xdd::generate(od, &file_name(path)?)?)
}

/// `project_file` is the name shown in the document header.
pub fn export_markdown(od: &ObjectDictionary, path: &Path, project_file: &str) -> Result<()> {
    check_values(od)?;
    write(path, export::markdown::generate(od, project_file))
}

/// Put a summary of the project linking to the Markdown page `md` into
/// `readme`, between `<!-- dictator:begin <project_file> -->` and the
/// matching end marker: replacing what is there, else appended at the end.
pub fn export_readme(
    od: &ObjectDictionary,
    readme: &Path,
    md: &Path,
    project_file: &str,
) -> Result<()> {
    let old = match std::fs::read_to_string(readme) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        old => old.with_context(|| format!("reading {}", readme.display()))?,
    };
    let nl = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let d = &od.device;
    let product = if d.product_name.is_empty() {
        Path::new(project_file)
            .file_stem()
            .map_or(project_file.into(), |s| s.to_string_lossy())
    } else {
        d.product_name.as_str().into()
    };
    let vendor = if d.vendor_name.is_empty() {
        String::new()
    } else {
        format!(" by {}", d.vendor_name)
    };
    // The objects the Markdown page lists.
    let count = od.enabled().filter(|(i, _)| *i >= 0x1000).count();
    // Absolute and without `..`, so the two paths can be compared.
    let norm = |p: &Path| -> Result<Vec<String>> {
        let mut v = Vec::new();
        for c in std::path::absolute(p)?.components() {
            match c {
                std::path::Component::ParentDir => drop(v.pop()),
                std::path::Component::CurDir => {}
                c => v.push(c.as_os_str().to_string_lossy().into_owned()),
            }
        }
        Ok(v)
    };
    let mut dir = norm(readme)?;
    dir.pop();
    let md = norm(md)?;
    let common = dir.iter().zip(&md).take_while(|(a, b)| a == b).count();
    let link = vec![".."; dir.len() - common]
        .into_iter()
        .chain(md[common..].iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join("/");
    let link = if link.contains([' ', '(', ')']) {
        format!("<{link}>")
    } else {
        link
    };
    let begin = format!("<!-- dictator:begin {project_file} -->");
    let end = format!("<!-- dictator:end {project_file} -->");
    let block = format!(
        "{begin}{nl}## Object dictionary{nl}{nl}**{product}**{vendor}: {count} objects. See [{link}]({link}).{nl}{end}"
    );
    // Markers count only on a line of their own, so a README may quote them.
    let find = |marker: &str, from: usize| {
        old[from..]
            .match_indices(marker)
            .map(|(i, _)| from + i)
            .find(|&i| {
                let rest = &old[i + marker.len()..];
                (i == 0 || old[..i].ends_with('\n'))
                    && (rest.is_empty() || rest.starts_with(['\r', '\n']))
            })
    };
    let text = match find(&begin, 0) {
        Some(b) => {
            let e = find(&end, b)
                .with_context(|| format!("{}: {begin} without {end}", readme.display()))?;
            format!("{}{block}{}", &old[..b], &old[e + end.len()..])
        }
        None if old.trim().is_empty() => format!("{block}{nl}"),
        None => format!("{}{nl}{nl}{block}{nl}", old.trim_end_matches(['\r', '\n'])),
    };
    write(readme, text)
}

/// The status line after opening or importing `count` objects from `path`.
#[cfg(any(feature = "gui", feature = "tui"))]
pub fn open_message(path: &Path, count: usize, warnings: &[String]) -> String {
    let msg = if is_import(path) {
        format!(
            "Imported {count} objects from {}; save to create a project file",
            path.display()
        )
    } else {
        format!("Opened {} ({count} objects)", path.display())
    };
    with_warnings(msg, warnings)
}

/// A status line followed by the warnings, if any.
#[cfg(any(feature = "gui", feature = "tui"))]
pub fn with_warnings(msg: String, warnings: &[String]) -> String {
    match warnings.len() {
        0 => msg,
        1 => format!("{msg} (1 warning: {})", warnings[0]),
        n => format!("{msg} ({n} warnings: {})", warnings.join("; ")),
    }
}

/// The status line after filling in the CANopenNode defaults.
#[cfg(any(feature = "gui", feature = "tui"))]
pub fn defaults_message(changes: &[String]) -> String {
    match changes.len() {
        0 => "CANopenNode defaults: nothing to fill in".into(),
        1 => "Filled in CANopenNode count labels and storage groups on 1 object".into(),
        n => format!("Filled in CANopenNode count labels and storage groups on {n} objects"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn asset(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/example")
            .join(name)
    }

    #[cfg(any(feature = "gui", feature = "tui"))]
    #[test]
    fn stored_path_is_relative_to_relative_project() -> Result<()> {
        let path = std::env::current_dir()?.join("gen/OD.c");
        assert_eq!(
            stored_export_path(Some(Path::new("device.objdict")), &path),
            "gen/OD.c"
        );
        Ok(())
    }

    #[test]
    fn example_files_open_without_value_problems() {
        for name in [
            "example.objdict",
            "example.xdd",
            "example.eds",
            "example.od",
            "example.dcf",
            "example-cia.dcf",
        ] {
            let (_, warnings) = open(&asset(name), None).unwrap();
            assert!(
                !warnings.iter().any(|w| w.contains("before exporting")),
                "{name}: {warnings:?}"
            );
        }
    }

    #[test]
    fn cia_dcf_imports_as_eds() {
        let (dcf, _) = open(&asset("example-cia.dcf"), None).unwrap();
        assert_eq!(dcf, open(&asset("example.eds"), None).unwrap().0);
        let (cf, _) = open(&asset("example.dcf"), None).unwrap();
        assert_eq!(cf.canfestival.node_name, "ExampleDevice");
    }

    /// A project from a CanFestival `.od` exports to XDD and comes back with
    /// all but what XDD has no place for: CanFestival settings, callbacks,
    /// save flags.
    #[test]
    fn od_import_round_trips_through_xdd() {
        let (mut od, _) = open(&asset("example.od"), None).unwrap();
        let back = xdd::parse(&xdd::generate(&od, "example.xdd").unwrap()).unwrap();
        od.canfestival = back.canfestival.clone();
        for o in od.objects.values_mut() {
            o.callback = false;
            o.subs.iter_mut().for_each(|s| s.save = false);
        }
        assert_eq!(back, od);
    }

    #[test]
    fn values_that_dont_fit_stop_every_export_and_warn_on_open() {
        let mut od = project::load(&asset("example.objdict")).unwrap();
        od.objects.get_mut(&0x1001).unwrap().subs[0].default = "300".into();

        let dir = std::env::temp_dir().join(format!("dictator-io-test-{}", std::process::id()));
        type Export = fn(&ObjectDictionary, &Path) -> Result<()>;
        let exports: [(&str, Export); 9] = [
            ("ObjDict.c", export_c),
            ("ObjDict.c", export_c_upstream),
            ("OD.c", |od, p| {
                export_canopennode(od, p, canopennode::DEFAULT_NAME)
            }),
            ("example.od", export_od),
            ("example.dcf", export_dcf),
            ("example.eds", export_eds),
            ("example-cia.dcf", export_cia_dcf),
            ("example.xdd", export_xdd),
            ("example.md", |od, p| {
                export_markdown(od, p, "example.objdict")
            }),
        ];
        for (name, export) in exports {
            let path = dir.join(name);
            let err = export(&od, &path).unwrap_err();
            assert_eq!(
                format!("{err:#}"),
                "not exported: 0x1001: default 300 does not fit UNSIGNED8"
            );
            assert!(!path.exists(), "{name} was written");
        }

        // Opening a project with such a value keeps it and says so.
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["bad.objdict", "bad.objdict.toml"] {
            let saved = dir.join(name);
            project::save(&od, &saved).unwrap();
            let (opened, warnings) = open(&saved, None).unwrap();
            assert_eq!(opened.objects[&0x1001].subs[0].default, "300", "{name}");
            assert_eq!(
                warnings,
                ["0x1001: default 300 does not fit UNSIGNED8; fix it before exporting"],
                "{name}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
