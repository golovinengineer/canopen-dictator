// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, anyhow, bail};
use canopen_dictator_canopennode::gen_c::DEFAULT_NAME;
use canopen_dictator_canopennode::{defaults, xdd};
use canopen_dictator_core::project;

mod cmake;
#[cfg(feature = "gui")]
mod gui;
mod io;
#[cfg(any(feature = "gui", feature = "tui"))]
mod note;
#[cfg(feature = "gui")]
mod settings;
#[cfg(feature = "tui")]
mod tui;

const USAGE: &str = "\
dictator - CANopen object dictionary editor

Usage:
  dictator [--gui | --tui] [PROJECT]
      Open the editor, optionally loading a .objdict project, or
      importing a CANopenEditor .xdd, an .eds or CiA 306 .dcf, or a CanFestival
      .od/.dcf.
      Started from a terminal it runs in the terminal; otherwise, or with
      --gui, it opens a window. --tui forces the terminal UI. The
      DICTATOR_UI environment variable (gui or tui) sets the default.

  dictator export PROJECT [--format FORMAT] [--c FILE.c] [--stack STACK]
                 [--canopennode FILE.c] [--od FILE.od] [--dcf FILE.dcf] [--eds FILE.eds]
                 [--cia-dcf FILE.dcf] [--xdd FILE.xdd] [--md FILE.md] [--prefix NAME]
                 [--readme FILE.md] [--strict] [--check]
      Generate C for a CANopen stack (+ .h next to it), a CanFestival .od/.dcf
      project, EDS, a CiA 306 DCF (the EDS with configured values, see README),
      a CANopenEditor XDD (disabled objects kept, marked) and Markdown docs.
      With no output option, use the project's stored export targets, relative
      to the project. --stack is the stack --c generates for: the
      project's [export] stack, else co_stack (the CanFestival fork); or canfestival
      (current upstream CanFestival), or canopennode (CANopenNode v4, as
      --canopennode). --format is the project's format:
      toml (.objdict), xdd (.xdd/.xdc/.xpd), od, dcf or eds; by default it comes
      from the file extension, anything else being toml, and a .dcf without
      CanFestival sections being eds. --prefix names the
      C symbols for this export: it replaces the project's CanFestival node
      name (NAME_Data, ..., and the .od/.dcf node name) and is the CANopenNode
      object dictionary name (NAME_RAM, NAME_ENTRY_H1000, ...; OD without
      --prefix). --canopennode warns about count labels that differ from
      CANopenNode's doc/objectDictionary.md and about a missing NMT, EM,
      HB_PROD or EM_PROD object, which its CANopen.c needs. --xdd warns
      about a DOMAIN default it doesn't keep and an OCTET_STRING without a
      default, which reads back as a DOMAIN. --strict fails without writing
      anything when importing a .od/.dcf, --canopennode or --xdd gives warnings.
      --readme puts a short summary linking to the --md page (needed) into
      FILE.md, between <!-- dictator:begin PROJECT --> and
      <!-- dictator:end PROJECT --> (PROJECT being the project's file name),
      appended at the end if they aren't there. --check writes nothing and
      fails, listing them, if any output files would change, for checking
      committed files in CI.

  dictator check PROJECT [--format FORMAT] [--stack STACK] [--strict]
      Load the project as export does and write nothing: fails on values
      that don't fit their type, and with --strict on import warnings too.
      With --stack canopennode it also warns as --canopennode does; other
      problems specific to one output show up only in export. To check
      that generated files are up to date, use export --check.

  dictator import FILE.xdd|FILE.eds|FILE.od|FILE.dcf OUT.objdict [--format FORMAT]
      Convert a CANopenEditor XDD, an EDS or CiA 306 DCF, or a CanFestival .od/.dcf
      into a project file; --format as for export.

  dictator canopennode-defaults PROJECT
      Fill in CANopenNode's count labels and storage groups on the standard
      objects of a .objdict project where they are empty, and print what
      was set. Values already set are kept. An empty storage group is
      taken as unset, though it also means RAM, so on a project imported
      from CANopenEditor's EDS or XDD, communication objects kept in RAM
      would move to PERSIST_COMM; it is meant for other projects.

  dictator cmake install | uninstall | dir
      install writes the CMake package for this binary to a per-user
      directory and registers it, so find_package(Dictator) works without
      hints; uninstall removes it; dir prints the directory.

  dictator -h | --help
      Print this help.

  dictator -V | -v | --version
      Print the version.
";

/// `export`, or with `check`, the same checks without writing anything.
fn export(args: &[String], check: bool) -> Result<()> {
    let command = if check { "check" } else { "export" };
    let mut input: Option<PathBuf> = None;
    let mut outputs: Vec<(String, PathBuf)> = Vec::new();
    let mut prefix: Option<String> = None;
    let mut format: Option<String> = None;
    let mut stack: Option<String> = None;
    let mut strict = false;
    let mut readme: Option<PathBuf> = None;
    let mut up_to_date = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--c" | "--canopennode" | "--od" | "--dcf" | "--eds" | "--cia-dcf" | "--xdd"
            | "--md"
                if !check =>
            {
                let path = it
                    .next()
                    .ok_or_else(|| anyhow!("{arg} needs a file path"))?;
                outputs.push((arg.clone(), PathBuf::from(path)));
            }
            "--readme" if !check => {
                let path = it
                    .next()
                    .ok_or_else(|| anyhow!("--readme needs a file path"))?;
                readme = Some(PathBuf::from(path));
            }
            "--check" if !check => up_to_date = true,
            "--prefix" if !check => {
                let name = it.next().ok_or_else(|| anyhow!("--prefix needs a name"))?;
                prefix = Some(name.clone());
            }
            "--format" => format = Some(format_arg(it.next())?),
            "--stack" => {
                let name = it.next().ok_or_else(|| anyhow!("--stack needs a name"))?;
                stack = Some(name.clone());
            }
            "--strict" => strict = true,
            other if other.starts_with("--") => bail!("unknown option {other}"),
            other if input.is_none() => input = Some(PathBuf::from(other)),
            other => bail!("unexpected argument {other}"),
        }
    }
    let input = input.ok_or_else(|| anyhow!("{command} needs a project file"))?;
    // Values that won't export fail here, once, rather than as a warning
    // from the open followed by the same text as the error.
    let (mut od, mut warnings) = io::open(&input, format.as_deref())?;
    let md = outputs
        .iter()
        .rfind(|(kind, _)| kind == "--md")
        .map(|(_, path)| path.clone());
    if readme.is_some() && md.is_none() {
        bail!("--readme needs --md: the block links to the Markdown page");
    }
    if outputs.is_empty() {
        outputs = io::export_targets(&od, Some(&input))
            .into_iter()
            .map(|(kind, path)| (kind.option().into(), path))
            .collect();
        if outputs.is_empty() && !check {
            bail!(
                "export needs at least one of --c, --canopennode, --od, --dcf, --eds, --cia-dcf, --xdd, --md; or set export targets in the project (GUI/TUI export)"
            );
        }
    }
    let stack = stack.or_else(|| od.export.stack.map(|s| s.short().into()));
    // What --c generates; co_stack, as before --stack, when not given.
    match stack.as_deref().unwrap_or("co_stack") {
        "co_stack" | "canfestival" => {}
        "canopennode" => {
            for (kind, _) in &mut outputs {
                if kind == "--c" {
                    *kind = "--canopennode".into();
                }
            }
        }
        other => bail!("unknown stack {other} (supported: co_stack, canopennode, canfestival)"),
    }
    if let Some(prefix) = &prefix {
        od.canfestival.node_name = prefix.clone();
    }
    io::check_values(&od)?;
    if stack.as_deref() == Some("canopennode")
        || outputs.iter().any(|(kind, _)| kind == "--canopennode")
    {
        warnings.extend(defaults::check(&od));
    }
    if outputs.iter().any(|(kind, _)| kind == "--xdd") {
        warnings.extend(xdd::warnings(&od));
    }
    // --c is CanFestival C here: canopennode turned it into --canopennode.
    if outputs.iter().any(|(kind, _)| {
        matches!(
            kind.as_str(),
            "--c" | "--od" | "--dcf" | "--eds" | "--cia-dcf"
        )
    }) {
        warnings.extend(od.without_no_access()?.1);
    }
    let failed = strict && !warnings.is_empty();
    print_warnings(warnings);
    if failed {
        bail!("not exported: --strict and there were warnings");
    }
    let project_name = input
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let readme = readme.zip(md);
    let run = || -> Result<()> {
        let done = |path: &Path| {
            if !up_to_date {
                println!("wrote {}", path.display());
            }
        };
        for (kind, path) in &outputs {
            match kind.as_str() {
                "--c" if stack.as_deref() == Some("canfestival") => {
                    io::export_c_upstream(&od, path)?
                }
                "--c" => io::export_c(&od, path)?,
                "--canopennode" => {
                    io::export_canopennode(&od, path, prefix.as_deref().unwrap_or(DEFAULT_NAME))?
                }
                "--od" => io::export_od(&od, path)?,
                "--dcf" => io::export_dcf(&od, path)?,
                "--eds" => io::export_eds(&od, path)?,
                "--cia-dcf" => io::export_cia_dcf(&od, path)?,
                "--xdd" => io::export_xdd(&od, path)?,
                _ => io::export_markdown(&od, path, project_name)?,
            }
            done(path);
        }
        if let Some((readme, md)) = &readme {
            io::export_readme(&od, readme, md, project_name)?;
            done(readme);
        }
        Ok(())
    };
    if !up_to_date {
        return run();
    }
    let stale = io::check_writes(run)?;
    if !stale.is_empty() {
        let files: Vec<_> = stale.iter().map(|p| p.display().to_string()).collect();
        bail!(
            "out of date (run the export without --check): {}",
            files.join(", ")
        );
    }
    Ok(())
}

fn print_warnings(warnings: Vec<String>) {
    for w in warnings {
        eprintln!("warning: {w}");
    }
}

/// The value of `--format`.
fn format_arg(value: Option<&String>) -> Result<String> {
    value
        .cloned()
        .ok_or_else(|| anyhow!("--format needs one of toml, xdd, od, dcf, eds"))
}

fn import(args: &[String]) -> Result<()> {
    let mut format = None;
    let mut files = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--format" => format = Some(format_arg(it.next())?),
            other if other.starts_with("--") => bail!("unknown option {other}"),
            other => files.push(other),
        }
    }
    let [input, output] = files[..] else {
        bail!("import needs an input .xdd, .eds, .od or .dcf and an output .objdict");
    };
    let (od, warnings) = io::open(Path::new(input), format.as_deref())?;
    print_warnings(warnings);
    let output_path = Path::new(output);
    io::create_parent(output_path)?;
    project::save(&od, output_path)?;
    println!("wrote {output}");
    Ok(())
}

fn canopennode_defaults(args: &[String]) -> Result<()> {
    let [project] = args else {
        bail!("canopennode-defaults needs a .objdict project file");
    };
    let path = Path::new(project);
    if io::is_import(path) {
        bail!("{project} is not a project; make one with `dictator import` first");
    }
    let mut od = project::load(path)?;
    let changes = defaults::apply(&mut od);
    if changes.is_empty() {
        println!("{project}: nothing to fill in");
        return Ok(());
    }
    for change in changes {
        println!("{change}");
    }
    project::save(&od, path)?;
    println!("wrote {project}");
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ui {
    Gui,
    Tui,
}

impl Ui {
    fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "gui" => Some(Ui::Gui),
            "tui" => Some(Ui::Tui),
            _ => None,
        }
    }

    fn built(self) -> bool {
        match self {
            Ui::Gui => cfg!(feature = "gui"),
            Ui::Tui => cfg!(feature = "tui"),
        }
    }
}

/// The front end to start: the one asked for with `--gui` / `--tui`, else
/// `DICTATOR_UI`, else the terminal UI when both stdin and stdout are a
/// terminal. An app started from Finder, the Dock or a desktop launcher has
/// no terminal and gets the window. When only one front end is built, the
/// automatic choice falls back to it; an explicit request does not.
fn choose_ui(flag: Option<Ui>) -> Result<Ui> {
    let env = std::env::var("DICTATOR_UI")
        .ok()
        .and_then(|v| Ui::parse(&v));
    let explicit = flag.or(env);
    let ui = explicit.unwrap_or_else(|| {
        if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
            Ui::Tui
        } else {
            Ui::Gui
        }
    });
    if ui.built() {
        return Ok(ui);
    }
    let other = if ui == Ui::Gui { Ui::Tui } else { Ui::Gui };
    match explicit {
        None if other.built() => Ok(other),
        _ => bail!(
            "this build of dictator has no {} user interface",
            if ui == Ui::Gui { "window" } else { "terminal" }
        ),
    }
}

/// Open the editor: `[--gui | --tui] [PROJECT]`.
fn edit(args: &[String]) -> Result<()> {
    let mut flag = None;
    let mut project = None;
    for arg in args {
        match arg.as_str() {
            "--gui" => flag = Some(Ui::Gui),
            "--tui" => flag = Some(Ui::Tui),
            other if other.starts_with('-') => bail!("unknown option {other}\n\n{USAGE}"),
            other if project.is_none() => project = Some(PathBuf::from(other)),
            other => bail!("unexpected argument {other}\n\n{USAGE}"),
        }
    }
    match choose_ui(flag)? {
        #[cfg(feature = "gui")]
        Ui::Gui => gui::run(project),
        #[cfg(feature = "tui")]
        Ui::Tui => tui::run(project),
        #[allow(unreachable_patterns)]
        _ => unreachable!("choose_ui only returns a front end that is built"),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("export") => export(&args[1..], false),
        Some("check") => export(&args[1..], true),
        Some("import") => import(&args[1..]),
        Some("canopennode-defaults") => canopennode_defaults(&args[1..]),
        Some("cmake") => cmake::command(&args[1..]),
        Some("-h" | "--help" | "help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some("-V" | "-v" | "--version") => {
            println!("dictator {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => edit(&args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            // dictatorw.exe started from Explorer has no stderr.
            #[cfg(all(windows, feature = "gui"))]
            if std::os::windows::io::AsRawHandle::as_raw_handle(&std::io::stderr()).is_null() {
                rfd::MessageDialog::new()
                    .set_level(rfd::MessageLevel::Error)
                    .set_title("Dictator")
                    .set_description(format!("{e:#}"))
                    .show();
            }
            ExitCode::FAILURE
        }
    }
}
