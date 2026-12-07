// SPDX-License-Identifier: MIT OR Apache-2.0

//! Slint front end: pushes the editing session into `App` global
//! properties and hands the edits the UI reports back to the [`Editor`].
//!
// TODO: undo/redo.
// TODO: validation panel (duplicate names, PDO mapping consistency, limits).
// TODO: PDO mapping editor, standard-object templates.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::Result;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use canopen_dictator_canopennode::defaults;
use canopen_dictator_canopennode::gen_c::DEFAULT_NAME;
use canopen_dictator_core::editor::{self, Editor, ListRow, SettingField};
use canopen_dictator_core::model::*;
use canopen_dictator_core::project;

use crate::io;
use crate::note::object_note;
use crate::settings::Settings;

slint::include_modules!();

struct Gui {
    ui: MainWindow,
    editor: RefCell<Editor>,
    objects: Rc<VecModel<ObjectRow>>,
    subs: Rc<VecModel<SubRow>>,
    settings: RefCell<Settings>,
}

struct ExportDialog<'a> {
    what: &'a str,
    default_name: &'a str,
    ext: &'a str,
}

fn names<T>(
    items: impl IntoIterator<Item = T>,
    f: impl Fn(T) -> &'static str,
) -> ModelRc<SharedString> {
    let v: Vec<SharedString> = items.into_iter().map(|i| f(i).into()).collect();
    ModelRc::new(VecModel::from(v))
}

fn object_row(index: u16, o: &Object) -> ObjectRow {
    ObjectRow {
        index: index as i32,
        index_text: format!("{index:04X}").into(),
        name: o.name.as_str().into(),
        kind: o.kind.short().to_uppercase().into(),
        disabled: o.disabled,
        header: false,
    }
}

fn sub_row(s: &SubObject) -> SubRow {
    SubRow {
        sub: s.sub as i32,
        sub_text: format!("{:02X}", s.sub).into(),
        name: s.name.as_str().into(),
        type_name: s.data_type.short().into(),
        access: s.access.short().into(),
        pdo: if s.pdo == PdoMapping::No {
            ""
        } else {
            s.pdo.short()
        }
        .into(),
        default_value: s.default.as_str().into(),
    }
}

fn form(fields: Vec<SettingField>) -> ModelRc<FormField> {
    let rows: Vec<FormField> = fields
        .into_iter()
        .map(|f| FormField {
            key: f.key.into(),
            label: f.label.into(),
            value: f.value.into(),
            hint: f.hint.into(),
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}

impl Gui {
    fn app(&self) -> App<'_> {
        self.ui.global::<App>()
    }

    /// Bring back the window size and pane widths of the last run. The UI
    /// clamps the pane widths to their limits, so no checks are needed here.
    fn restore_layout(&self) {
        let s = self.settings.borrow();
        let app = self.app();
        if let Some(w) = s.number("panes", "list-width") {
            app.set_wanted_list_width(w);
        }
        if let Some(w) = s.number("panes", "inspector-width") {
            app.set_wanted_inspector_width(w);
        }
        let window = self.ui.window();
        if let (Some(w), Some(h)) = (s.number("window", "width"), s.number("window", "height"))
            && w > 0.0
            && h > 0.0
        {
            // The window's minimum size still applies.
            window.set_size(slint::LogicalSize::new(w, h));
        }
        if s.flag("window", "maximized") == Some(true) {
            window.set_maximized(true);
        }
    }

    /// Remember the window size and pane widths for the next run. Called
    /// while the window is still shown, as it is about to close.
    fn save_layout(&self) {
        let mut s = self.settings.borrow_mut();
        let app = self.app();
        s.set_number("panes", "list-width", app.get_wanted_list_width());
        s.set_number("panes", "inspector-width", app.get_wanted_inspector_width());
        let window = self.ui.window();
        let maximized = window.is_maximized();
        // A maximized or full-screen window is the size of the screen; keep
        // the size it goes back to instead.
        if !maximized && !window.is_fullscreen() {
            let size = window.size().to_logical(window.scale_factor());
            s.set_number("window", "width", size.width);
            s.set_number("window", "height", size.height);
        }
        s.set_flag("window", "maximized", maximized);
        if let Err(e) = s.save() {
            eprintln!("dictator: settings not saved: {e:#}");
        }
    }

    fn status(&self, text: impl Into<SharedString>) {
        self.app().set_status(text.into());
        self.app().set_status_is_error(false);
    }

    fn error(&self, e: impl std::fmt::Display) {
        self.app().set_status(format!("{e:#}").into());
        self.app().set_status_is_error(true);
    }

    /// Show in the title whether the dictionary has unsaved changes.
    fn refresh_dirty(&self) {
        let dirty = self.editor.borrow().dirty();
        self.app().set_dirty(dirty);
    }

    // ------------------------------------------------------------ refresh

    fn refresh_title(&self) {
        let ed = self.editor.borrow();
        self.app().set_file_label(ed.file_label().into());
        self.app().set_dirty(ed.dirty());
    }

    fn refresh_objects(&self) {
        let ed = self.editor.borrow();
        let rows: Vec<ObjectRow> = ed
            .visible_objects()
            .into_iter()
            .map(|row| match row {
                ListRow::Header(title) => ObjectRow {
                    name: title.into(),
                    header: true,
                    index: -1,
                    ..Default::default()
                },
                ListRow::Object(index) => object_row(index, &ed.od.objects[&index]),
            })
            .collect();
        self.objects.set_vec(rows);
        self.app()
            .set_selected_index(ed.selected().map(i32::from).unwrap_or(-1));
        drop(ed);
        self.reveal();
    }

    /// Scroll the selected object and subindex into view.
    fn reveal(&self) {
        let selected = self.editor.borrow().selected().map(i32::from);
        let row = selected
            .and_then(|index| {
                self.objects
                    .iter()
                    .position(|r| !r.header && r.index == index)
            })
            .map_or(-1, |row| row as i32);
        let app = self.app();
        app.set_selected_row(row);
        app.set_reveal_serial(app.get_reveal_serial().wrapping_add(1));
    }

    fn refresh_object(&self) {
        let ed = self.editor.borrow();
        let app = self.app();
        app.set_selected_index(ed.selected().map(i32::from).unwrap_or(-1));
        let Some((index, obj)) = ed.selected_object() else {
            app.set_has_object(false);
            app.set_has_sub(false);
            self.subs.set_vec(Vec::new());
            return;
        };
        app.set_has_object(true);
        app.set_obj_is_var(obj.kind == ObjectKind::Var);
        app.set_obj_index_text(format!("{index:04X}").into());
        app.set_obj_name(obj.name.as_str().into());
        app.set_obj_kind(
            ObjectKind::ALL
                .iter()
                .position(|k| *k == obj.kind)
                .unwrap_or(0) as i32,
        );
        app.set_obj_enabled(!obj.disabled);
        app.set_obj_callback(obj.callback);
        app.set_obj_storage_group(obj.storage_group.as_str().into());
        app.set_obj_count_label(obj.count_label.as_str().into());
        app.set_obj_flags_pdo(obj.flags_pdo);
        app.set_obj_objflags(obj.obj_flags.to_string().into());
        app.set_obj_description(obj.description.as_str().into());
        app.set_obj_note(object_note(&ed.od.canfestival, index).into());
        self.subs
            .set_vec(obj.subs.iter().map(sub_row).collect::<Vec<_>>());
        drop(ed);
        self.refresh_sub();
        self.reveal();
    }

    fn refresh_sub(&self) {
        let ed = self.editor.borrow();
        let app = self.app();
        app.set_selected_sub(ed.selected_sub().map(|p| p as i32).unwrap_or(-1));
        let Some(s) = ed.selected_sub_object() else {
            app.set_has_sub(false);
            return;
        };
        app.set_has_sub(true);
        app.set_sub_name(s.name.as_str().into());
        app.set_sub_type(
            DataType::ALL
                .iter()
                .position(|t| *t == s.data_type)
                .unwrap_or(0) as i32,
        );
        app.set_sub_access(Access::ALL.iter().position(|t| *t == s.access).unwrap_or(0) as i32);
        app.set_sub_pdo(
            PdoMapping::ALL
                .iter()
                .position(|t| *t == s.pdo)
                .unwrap_or(0) as i32,
        );
        app.set_sub_srdo(Srdo::ALL.iter().position(|t| *t == s.srdo).unwrap_or(0) as i32);
        app.set_sub_default(s.default.as_str().into());
        app.set_sub_min(s.min.as_str().into());
        app.set_sub_max(s.max.as_str().into());
        app.set_sub_description(s.description.as_str().into());
        app.set_sub_save(s.save);
        app.set_sub_string_length_min(s.string_length_min.to_string().into());
        app.set_sub_is_string(s.data_type.is_string());
    }

    fn refresh_settings(&self) {
        let ed = self.editor.borrow();
        let d = &ed.od.device;
        let app = self.app();
        app.set_lss_slave(d.lss_slave);
        app.set_lss_master(d.lss_master);
        app.set_boot_up_slave(d.boot_up_slave);
        app.set_boot_up_master(d.boot_up_master);
        app.set_dummy_usage(ModelRc::new(VecModel::from(
            (1..=7u16)
                .map(|t| d.dummy_usage.contains(&t))
                .collect::<Vec<_>>(),
        )));
        app.set_device_fields(form(ed.device_fields()));
        app.set_canfestival_fields(form(ed.canfestival_fields()));
        app.set_ds302(ed.od.canfestival.ds302);
        app.set_export_stack(ed.od.export.stack.map_or(0, |stack| match stack {
            Stack::CoStack => 1,
            Stack::CanopenNode => 2,
            Stack::Canfestival => 3,
        }));
        let targets = [
            (io::ExportTarget::C, &ed.od.export.c),
            (io::ExportTarget::Od, &ed.od.export.od),
            (io::ExportTarget::Dcf, &ed.od.export.dcf),
            (io::ExportTarget::Eds, &ed.od.export.eds),
            (io::ExportTarget::CiaDcf, &ed.od.export.cia_dcf),
            (io::ExportTarget::Markdown, &ed.od.export.md),
            (io::ExportTarget::Xdd, &ed.od.export.xdd),
        ]
        .into_iter()
        .filter(|(_, path)| !path.is_empty())
        .map(|(target, path)| FormField {
            key: "".into(),
            label: target.label().into(),
            value: path.as_str().into(),
            hint: "".into(),
        })
        .collect::<Vec<_>>();
        app.set_export_targets(ModelRc::new(VecModel::from(targets)));
    }

    fn refresh_all(&self) {
        self.refresh_title();
        self.refresh_objects();
        self.refresh_object();
        self.refresh_settings();
    }

    /// Update the list row of the selected object in place.
    fn update_object_row(&self) {
        let ed = self.editor.borrow();
        let Some((index, obj)) = ed.selected_object() else {
            return;
        };
        for i in 0..self.objects.row_count() {
            if self
                .objects
                .row_data(i)
                .is_some_and(|r| !r.header && r.index == index as i32)
            {
                self.objects.set_row_data(i, object_row(index, obj));
            }
        }
    }

    /// Update the table row of the selected subindex in place.
    fn update_sub_row(&self) {
        let ed = self.editor.borrow();
        if let (Some(pos), Some(s)) = (ed.selected_sub(), ed.selected_sub_object()) {
            self.subs.set_row_data(pos, sub_row(s));
        }
    }

    // ------------------------------------------------------------ editing

    fn object_edited(&self, key: &str, value: &str) -> Result<()> {
        self.editor.borrow_mut().edit_object(key, value)?;
        match key {
            "index" => {
                self.refresh_objects();
                self.refresh_object();
            }
            "name" => {
                self.update_object_row();
                // A VAR's value is named after the object.
                if self
                    .editor
                    .borrow()
                    .selected_object()
                    .is_some_and(|(_, o)| o.kind == ObjectKind::Var)
                {
                    self.update_sub_row();
                    self.app().set_sub_name(value.into());
                }
            }
            "kind" => {
                self.update_object_row();
                self.refresh_object();
            }
            "enabled" => self.update_object_row(),
            _ => {}
        }
        self.refresh_dirty();
        Ok(())
    }

    fn sub_edited(&self, key: &str, value: &str) -> Result<()> {
        // A refused default/min/max leaves the typed text in its field, with
        // the red outline and the reason in the status bar, so the user can
        // finish typing; leaving the field puts the stored value back.
        self.editor.borrow_mut().edit_sub(key, value)?;
        self.update_sub_row();
        if key == "type" {
            self.app().set_sub_is_string(
                self.editor
                    .borrow()
                    .selected_sub_object()
                    .is_some_and(|s| s.data_type.is_string()),
            );
        }
        self.refresh_dirty();
        let problem = match key {
            "type" | "default" | "min" | "max" => self.editor.borrow().value_problem(),
            _ => None,
        };
        match problem {
            // The outline of a value that won't export follows the texts and
            // the type by itself; say why it turned red.
            Some(problem) => self.error(problem),
            None if self.app().get_status_is_error() => self.status(""),
            None => {}
        }
        Ok(())
    }

    /// Show the stored default, minimum and maximum again, dropping text
    /// that was refused while typing.
    fn sub_values_left(&self) {
        let ed = self.editor.borrow();
        let Some(s) = ed.selected_sub_object() else {
            return;
        };
        let app = self.app();
        app.set_sub_default(s.default.as_str().into());
        app.set_sub_min(s.min.as_str().into());
        app.set_sub_max(s.max.as_str().into());
    }

    fn add_object(&self, index: &str, name: &str, kind: &str) -> Result<()> {
        let index = self.editor.borrow_mut().add_object(index, name, kind)?;
        self.app().set_filter("".into());
        self.refresh_dirty();
        self.refresh_objects();
        self.refresh_object();
        self.status(format!("Added object 0x{index:04X}"));
        Ok(())
    }

    fn delete_object(&self) -> Result<()> {
        let removed = self.editor.borrow_mut().delete_object()?;
        self.refresh_dirty();
        self.refresh_objects();
        self.refresh_object();
        self.status(format!("Deleted object 0x{removed:04X}"));
        Ok(())
    }

    fn add_sub(&self) -> Result<()> {
        self.editor.borrow_mut().add_sub()?;
        self.refresh_dirty();
        self.refresh_object();
        Ok(())
    }

    fn delete_sub(&self) -> Result<()> {
        self.editor.borrow_mut().delete_sub()?;
        self.refresh_dirty();
        self.refresh_object();
        Ok(())
    }

    fn settings_edited(&self, key: &str, value: &str) -> Result<()> {
        self.editor.borrow_mut().edit_setting(key, value)?;
        if matches!(key, "profile" | "ds302")
            && let ed = self.editor.borrow()
            && let Some(index) = ed.selected()
        {
            self.app()
                .set_obj_note(object_note(&ed.od.canfestival, index).into());
        }
        self.refresh_dirty();
        self.status("");
        Ok(())
    }

    // -------------------------------------------------------------- files

    /// Offer to save unsaved changes before they would be lost. Returns
    /// whether to go ahead: false on Cancel, or when saving failed or the
    /// Save As dialog was cancelled.
    fn settle_unsaved(&self) -> bool {
        if !self.editor.borrow().dirty() {
            return true;
        }
        const SAVE: &str = "Save";
        const DONT_SAVE: &str = "Don't Save";
        let label = self.app().get_file_label();
        let answer = rfd::MessageDialog::new()
            .set_title("Unsaved changes")
            .set_description(format!("Save the changes to {label}?"))
            .set_buttons(rfd::MessageButtons::YesNoCancelCustom(
                SAVE.into(),
                DONT_SAVE.into(),
                "Cancel".into(),
            ))
            .show();
        match answer {
            rfd::MessageDialogResult::Custom(b) if b == SAVE => match self.save_project() {
                Ok(()) => !self.editor.borrow().dirty(),
                Err(e) => {
                    self.error(e);
                    false
                }
            },
            rfd::MessageDialogResult::Custom(b) if b == DONT_SAVE => true,
            _ => false,
        }
    }

    fn load(&self, od: ObjectDictionary, path: Option<PathBuf>, dirty: bool) {
        *self.editor.borrow_mut() = Editor::new(od, path, dirty);
        self.app().set_filter("".into());
        self.refresh_all();
    }

    fn open_path(&self, path: &Path) -> Result<()> {
        let (od, warnings) = io::open(path, None)?;
        let message = io::open_message(path, od.objects.len(), &warnings);
        if io::is_import(path) {
            // An import becomes an unsaved project; Save asks for a TOML path.
            self.load(od, None, true);
        } else {
            self.load(od, Some(path.to_path_buf()), false);
        }
        self.status(message);
        Ok(())
    }

    fn dialog(&self) -> rfd::FileDialog {
        match self.editor.borrow().project_dir() {
            Some(dir) => rfd::FileDialog::new().set_directory(dir),
            None => rfd::FileDialog::new(),
        }
    }

    fn open_project(&self) -> Result<()> {
        if !self.settle_unsaved() {
            return Ok(());
        }
        let picked = self
            .dialog()
            .add_filter(
                "Object dictionary",
                &["objdict", "toml", "xdd", "xdc", "eds", "od", "dcf"],
            )
            .pick_file();
        match picked {
            Some(path) => self.open_path(&path),
            None => Ok(()),
        }
    }

    fn save_to(&self, path: PathBuf) -> Result<()> {
        self.editor.borrow_mut().save_to(path.clone())?;
        self.refresh_title();
        self.status(format!("Saved {}", path.display()));
        Ok(())
    }

    fn save_project_as(&self) -> Result<()> {
        let suggested = {
            let ed = self.editor.borrow();
            match ed.path {
                Some(_) => ed.file_label().to_string(),
                None => format!("project.{}", project::EXTENSION),
            }
        };
        match self
            .dialog()
            .add_filter("Object dictionary project", &["objdict", "toml"])
            .set_file_name(suggested)
            .save_file()
        {
            Some(path) => self.save_to(path),
            None => Ok(()),
        }
    }

    fn save_project(&self) -> Result<()> {
        let path = self.editor.borrow().path.clone();
        match path {
            Some(path) => self.save_to(path),
            None => self.save_project_as(),
        }
    }

    /// Ask for a target and run an exporter; `warnings` go into the status.
    fn export(
        &self,
        kind: io::ExportTarget,
        stack: Option<Stack>,
        dialog: ExportDialog<'_>,
        run: impl FnOnce(&ObjectDictionary, &Path) -> Result<()>,
    ) -> Result<()> {
        let Some(path) = self
            .dialog()
            .add_filter(dialog.what, &[dialog.ext])
            .set_file_name(dialog.default_name)
            .save_file()
        else {
            return Ok(());
        };
        let warnings = io::export_warnings(&self.editor.borrow().od, kind, stack);
        run(&self.editor.borrow().od, &path)?;
        io::remember_export(&mut self.editor.borrow_mut(), kind, &path, stack);
        self.refresh_dirty();
        self.refresh_settings();
        self.status(io::with_warnings(
            format!("Exported {} to {}", dialog.what, path.display()),
            &warnings,
        ));
        Ok(())
    }

    fn export_again(&self) -> Result<()> {
        let ed = self.editor.borrow();
        let (count, warnings) = io::export_all(&ed.od, ed.path.as_deref(), ed.file_label())?;
        drop(ed);
        if count == 0 {
            self.status("No export targets yet; export once from the Export menu");
        } else {
            self.status(io::with_warnings(
                format!("Exported {count} targets"),
                &warnings,
            ));
        }
        Ok(())
    }

    /// Started from outside an Applications folder (the disk image,
    /// Downloads, App Translocation), offer to copy the app to
    /// /Applications, relaunch it from there with `project` and quit. The
    /// original is left where it is.
    #[cfg(target_os = "macos")]
    fn offer_move_to_applications(&self, project: Option<&Path>) -> Result<()> {
        use anyhow::{Context, bail};
        const TARGET: &str = "/Applications/Dictator.app";
        let exe = std::env::current_exe()?.canonicalize()?;
        let Some(bundle) = exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
        else {
            return Ok(());
        };
        if bundle.starts_with("/Applications")
            || std::env::var_os("HOME")
                .is_some_and(|h| bundle.starts_with(Path::new(&h).join("Applications")))
            || self
                .settings
                .borrow()
                .flag("macos", "offer-move-to-applications")
                == Some(false)
        {
            return Ok(());
        }
        const MOVE: &str = "Move";
        const DONT_ASK: &str = "Don't Ask Again";
        let answer = rfd::MessageDialog::new()
            .set_title("Move to Applications")
            .set_description(
                "Move Dictator to the Applications folder? \
                 Started from here, the command line tool and the CMake package \
                 would point at a place that may go away.",
            )
            .set_buttons(rfd::MessageButtons::YesNoCancelCustom(
                MOVE.into(),
                "Not Now".into(),
                DONT_ASK.into(),
            ))
            .show();
        match answer {
            rfd::MessageDialogResult::Custom(b) if b == MOVE => {}
            rfd::MessageDialogResult::Custom(b) if b == DONT_ASK => {
                // Saved with the window layout on quit.
                self.settings
                    .borrow_mut()
                    .set_flag("macos", "offer-move-to-applications", false);
                return Ok(());
            }
            _ => return Ok(()),
        }
        const BY_HAND: &str = "drag Dictator.app there in the Finder";
        // Copied next to the target and swapped in, so a failed copy leaves
        // an installed app as it was.
        const NEW: &str = "/Applications/.Dictator.app.new";
        const OLD: &str = "/Applications/.Dictator.app.old";
        let _ = std::fs::remove_dir_all(NEW);
        let _ = std::fs::remove_dir_all(OLD);
        // This very code was already allowed to run; with the quarantine the
        // copy would be translocated again. ditto clones the attributes even
        // with --noqtn, so xattr removes it.
        let out = std::process::Command::new("sh")
            .args([
                "-c",
                r#"ditto "$1" "$2" && xattr -drs com.apple.quarantine "$2""#,
                "sh",
            ])
            .args([bundle, Path::new(NEW)])
            .output()
            .context("running ditto")?;
        if !out.status.success() {
            let _ = std::fs::remove_dir_all(NEW);
            let stderr = String::from_utf8_lossy(&out.stderr);
            bail!(
                "Couldn't copy Dictator to /Applications ({}); {BY_HAND}",
                stderr.trim()
            );
        }
        match std::fs::rename(TARGET, OLD) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                let _ = std::fs::remove_dir_all(NEW);
                bail!("Couldn't replace {TARGET} ({e}); {BY_HAND}")
            }
            _ => {}
        }
        if let Err(e) = std::fs::rename(NEW, TARGET) {
            let _ = std::fs::rename(OLD, TARGET);
            let _ = std::fs::remove_dir_all(NEW);
            bail!("Couldn't replace {TARGET} ({e}); {BY_HAND}");
        }
        let _ = std::fs::remove_dir_all(OLD);
        let mut open = std::process::Command::new("open");
        open.args(["-n", TARGET]);
        if let Some(project) = project {
            open.arg("--args").arg(std::path::absolute(project)?);
        }
        let status = open.status().context("running open")?;
        if !status.success() {
            bail!("Couldn't start {TARGET}");
        }
        // Nothing was edited yet and the copy reopens the project, so no
        // unsaved-changes prompt (an import counts as unsaved).
        self.save_layout();
        self.ui.hide()?;
        Ok(())
    }
}

/// Run a handler and show its error in the status bar.
fn report(gui: &Gui, result: Result<()>) {
    if let Err(e) = result {
        gui.error(e);
    }
}

/// Links `/usr/local/bin/dictator` to this binary, or removes that link,
/// asking for the admin password only when the user can't change it.
/// Returns the status line.
#[cfg(target_os = "macos")]
fn command_line_tool(install: bool) -> Result<String> {
    use anyhow::{Context, anyhow, bail};
    const LINK: &str = "/usr/local/bin/dictator";
    // Canonical, so an app started through the link doesn't link to itself.
    let exe = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .context("finding the dictator binary")?;
    let is_link = std::fs::symlink_metadata(LINK).map(|m| m.is_symlink());
    let ours = std::fs::canonicalize(LINK).is_ok_and(|target| target == exe);
    let (command, prompt, done) = match (install, &is_link) {
        (_, Ok(false)) => return Ok(format!("{LINK} is not a link; left it alone")),
        (true, _) if ours => return Ok(format!("{LINK} already links to {}", exe.display())),
        (true, _) if exe.starts_with("/private/var/folders") => {
            return Ok("Move Dictator.app to Applications first, then try again".into());
        }
        (true, _) => {
            let path = exe
                .to_str()
                .ok_or_else(|| anyhow!("{} is not a UTF-8 path", exe.display()))?;
            let quoted = format!("'{}'", path.replace('\'', r"'\''"));
            (
                format!(
                    "mkdir -p /usr/local/bin && {{ [ -L {LINK} ] || [ ! -e {LINK} ]; }} && ln -sfh {quoted} {LINK}"
                ),
                format!(
                    "Dictator wants to link {LINK} to itself so you can run dictator in Terminal."
                ),
                format!("Linked {LINK} to {path}"),
            )
        }
        (false, _) if ours => (
            format!("[ -L {LINK} ] && rm {LINK}"),
            format!("Dictator wants to remove the link {LINK}."),
            format!("Removed {LINK}"),
        ),
        (false, Ok(true)) => return Ok(format!("{LINK} links elsewhere; left it alone")),
        (false, Err(_)) => return Ok(format!("{LINK} is not installed")),
    };
    // Without the admin prompt when the user may change /usr/local/bin.
    // Only a link is replaced or removed: one made since the check above
    // makes the new link fail.
    let direct = if install {
        std::fs::create_dir_all("/usr/local/bin")
            .and_then(|()| match is_link {
                Ok(true) => std::fs::remove_file(LINK),
                _ => Ok(()),
            })
            .and_then(|()| std::os::unix::fs::symlink(&exe, LINK))
    } else {
        std::fs::remove_file(LINK)
    };
    match direct {
        Ok(()) => return Ok(done),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {}
        Err(e) => return Err(e).with_context(|| format!("changing {LINK}")),
    }
    // The command and the prompt go in as arguments, so AppleScript doesn't
    // parse them.
    let out = std::process::Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "do shell script item 1 of argv with prompt item 2 of argv with administrator privileges",
            "-e",
            "end run",
            &command,
            &prompt,
        ])
        .output()
        .context("running osascript")?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        Ok(done)
    } else if stderr.contains("(-128)") {
        Ok("Cancelled; nothing changed".into())
    } else {
        bail!("{}", stderr.trim())
    }
}

pub fn run(initial: Option<PathBuf>) -> Result<()> {
    let ui = MainWindow::new()?;
    // On Wayland and X11, matches the window to its .desktop file and icon.
    slint::set_xdg_app_id("io.github.golovinengineer.dictator")?;
    let gui = Rc::new(Gui {
        ui,
        editor: RefCell::new(Editor::default()),
        objects: Rc::new(VecModel::default()),
        subs: Rc::new(VecModel::default()),
        settings: RefCell::new(Settings::load()),
    });
    gui.restore_layout();
    let app = gui.app();
    app.set_objects(gui.objects.clone().into());
    app.set_subs(gui.subs.clone().into());
    app.set_version(env!("CARGO_PKG_VERSION").into());
    app.set_kind_names(names(ObjectKind::ALL, ObjectKind::short));
    app.set_type_names(names(DataType::ALL, DataType::cia_name));
    app.set_access_names(names(Access::ALL, Access::short));
    app.set_pdo_names(names(PdoMapping::ALL, PdoMapping::short));
    app.set_srdo_names(names(Srdo::ALL, Srdo::short));

    gui.load(ObjectDictionary::new_default(), None, false);
    gui.status("New project");
    if let Some(path) = &initial {
        report(&gui, gui.open_path(path));
    }

    // Each handler holds a weak reference so the window can be dropped.
    macro_rules! on {
        ($register:ident, |$g:ident $(, $arg:ident)*| $body:expr) => {{
            let weak = Rc::downgrade(&gui);
            app.$register(move |$($arg),*| {
                if let Some($g) = weak.upgrade() {
                    let result: Result<()> = $body;
                    report(&$g, result);
                }
            });
        }};
    }

    on!(on_new_project, |g| {
        if g.settle_unsaved() {
            g.load(ObjectDictionary::new_default(), None, false);
            g.status("New project");
        }
        Ok(())
    });
    on!(on_open_project, |g| g.open_project());
    on!(on_save_project, |g| g.save_project());
    on!(on_save_project_as, |g| g.save_project_as());
    on!(on_export_again, |g| g.export_again());
    on!(on_export_c, |g| g.export(
        io::ExportTarget::C,
        Some(Stack::CoStack),
        ExportDialog {
            what: "CanFestival C code (co_stack)",
            default_name: "ObjDict.c",
            ext: "c",
        },
        io::export_c
    ));
    on!(on_export_c_upstream, |g| g.export(
        io::ExportTarget::C,
        Some(Stack::Canfestival),
        ExportDialog {
            what: "CanFestival C code (upstream)",
            default_name: "ObjDict.c",
            ext: "c",
        },
        io::export_c_upstream
    ));
    on!(on_export_canopennode, |g| {
        g.export(
            io::ExportTarget::C,
            Some(Stack::CanopenNode),
            ExportDialog {
                what: "CANopenNode C code",
                default_name: "OD.c",
                ext: "c",
            },
            |od, path| io::export_canopennode(od, path, DEFAULT_NAME),
        )
    });
    on!(on_export_od, |g| g.export(
        io::ExportTarget::Od,
        None,
        ExportDialog {
            what: "CanFestival project",
            default_name: "ObjDict.od",
            ext: "od",
        },
        io::export_od
    ));
    on!(on_export_dcf, |g| g.export(
        io::ExportTarget::Dcf,
        None,
        ExportDialog {
            what: "CanFestival project",
            default_name: "ObjDict.dcf",
            ext: "dcf",
        },
        io::export_dcf
    ));
    on!(on_export_eds, |g| {
        let name = format!("{}.eds", g.editor.borrow().project_stem());
        g.export(
            io::ExportTarget::Eds,
            None,
            ExportDialog {
                what: "EDS",
                default_name: &name,
                ext: "eds",
            },
            io::export_eds,
        )
    });
    on!(on_export_cia_dcf, |g| {
        let name = format!("{}.dcf", g.editor.borrow().project_stem());
        g.export(
            io::ExportTarget::CiaDcf,
            None,
            ExportDialog {
                what: "DCF (CiA 306)",
                default_name: &name,
                ext: "dcf",
            },
            io::export_cia_dcf,
        )
    });
    on!(on_export_xdd, |g| {
        let name = format!("{}.xdd", g.editor.borrow().project_stem());
        g.export(
            io::ExportTarget::Xdd,
            None,
            ExportDialog {
                what: "CANopenEditor XDD",
                default_name: &name,
                ext: "xdd",
            },
            io::export_xdd,
        )
    });
    on!(on_export_docs, |g| {
        let stem = g.editor.borrow().project_stem();
        let project = g.app().get_file_label().to_string();
        g.export(
            io::ExportTarget::Markdown,
            None,
            ExportDialog {
                what: "documentation",
                default_name: &format!("{stem}.md"),
                ext: "md",
            },
            |od, path| io::export_markdown(od, path, &project),
        )
    });
    on!(on_canopennode_defaults, |g| {
        let changes = defaults::apply(&mut g.editor.borrow_mut().od);
        g.refresh_dirty();
        g.status(io::defaults_message(&changes));
        Ok(())
    });
    on!(on_install_cmake_package, |g| crate::cmake::install()
        .and_then(|_| crate::cmake::dir())
        .map(|dir| g.status(format!(
            "Installed the CMake package in {}",
            dir.display()
        ))));
    #[cfg(target_os = "macos")]
    on!(on_install_command_line_tool, |g| command_line_tool(true)
        .map(|done| g.status(done)));
    #[cfg(target_os = "macos")]
    on!(on_uninstall_command_line_tool, |g| command_line_tool(false)
        .map(|done| g.status(done)));
    // Hiding the only window ends `run()`.
    on!(on_quit, |g| {
        if g.settle_unsaved() {
            g.save_layout();
            g.ui.hide().map_err(Into::into)
        } else {
            Ok(())
        }
    });
    on!(on_filter_changed, |g, text| {
        g.editor.borrow_mut().set_filter(&text);
        g.refresh_objects();
        Ok(())
    });
    on!(on_select_object, |g, index| {
        g.editor
            .borrow_mut()
            .select_object(u16::try_from(index).ok());
        g.refresh_object();
        Ok(())
    });
    on!(on_add_object, |g, index, name, kind| g
        .add_object(&index, &name, &kind));
    on!(on_delete_object, |g| g.delete_object());
    on!(on_object_edited, |g, key, value| {
        let result = g.object_edited(&key, &value);
        if result.is_err() {
            // Put the displayed values back in line with the model.
            g.refresh_object();
        }
        result
    });
    on!(on_select_sub, |g, pos| {
        g.editor.borrow_mut().select_sub(usize::try_from(pos).ok());
        g.refresh_sub();
        Ok(())
    });
    on!(on_add_sub, |g| g.add_sub());
    on!(on_delete_sub, |g| g.delete_sub());
    on!(on_sub_edited, |g, key, value| g.sub_edited(&key, &value));
    on!(on_sub_value_left, |g| {
        g.sub_values_left();
        Ok(())
    });
    on!(on_settings_edited, |g, key, value| g
        .settings_edited(&key, &value));

    // Pure checks behind the red outline of fields whose text won't be accepted.
    let weak = Rc::downgrade(&gui);
    app.on_index_ok(move |text, current| {
        weak.upgrade().is_none_or(|g| {
            g.editor
                .borrow()
                .index_ok(&text, u16::try_from(current).ok())
        })
    });
    app.on_value_ok(|key, default, min, max, type_index| {
        let t = usize::try_from(type_index)
            .ok()
            .and_then(|i| DataType::ALL.get(i).copied());
        t.is_none_or(|t| editor::value_field_ok(&key, &default, &min, &max, t))
    });
    let weak = Rc::downgrade(&gui);
    app.on_setting_ok(move |key, value| {
        weak.upgrade()
            .is_none_or(|g| g.editor.borrow().setting_ok(&key, &value))
    });

    let weak = Rc::downgrade(&gui);
    gui.ui
        .window()
        .on_close_requested(move || match weak.upgrade() {
            Some(g) if !g.settle_unsaved() => slint::CloseRequestResponse::KeepWindowShown,
            Some(g) => {
                g.save_layout();
                slint::CloseRequestResponse::HideWindow
            }
            None => slint::CloseRequestResponse::HideWindow,
        });

    // Finder, Open With and the Dock send the files to open to the app
    // delegate, at launch as well as later. The delegate is winit's, which
    // doesn't take them: add the method to its class.
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::AnyObject;
        use objc2_app_kit::NSApplication;
        use objc2_foundation::{NSArray, NSURL};
        let weak = Rc::downgrade(&gui);
        let open_urls = block2::RcBlock::new(
            move |_: &AnyObject, _: &NSApplication, urls: &NSArray<NSURL>| {
                if let Some(g) = weak.upgrade()
                    && let Some(path) = urls.iter().find_map(|url| url.to_file_path())
                    && g.settle_unsaved()
                {
                    report(&g, g.open_path(&path));
                }
            },
        );
        let mtm = objc2::MainThreadMarker::new().expect("Slint runs on the main thread");
        if let Some(delegate) = NSApplication::sharedApplication(mtm).delegate() {
            // SAFETY: the block takes self, then the arguments of the method,
            // whose type encoding is "v@:@@"; the runtime copies the block.
            let added = unsafe {
                let imp = objc2::ffi::imp_implementationWithBlock(
                    block2::RcBlock::as_ptr(&open_urls).cast(),
                );
                objc2::ffi::class_addMethod(
                    std::ptr::from_ref(AsRef::<AnyObject>::as_ref(&*delegate).class()).cast_mut(),
                    objc2::sel!(application:openURLs:),
                    imp,
                    c"v@:@@".as_ptr(),
                )
            };
            debug_assert!(added.as_bool(), "winit now handles application:openURLs:");
        }
    }

    // Asked once the window is up and before anything is edited.
    #[cfg(target_os = "macos")]
    {
        let weak = Rc::downgrade(&gui);
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(g) = weak.upgrade() {
                // A document from the Finder arrives before this, not in `initial`.
                let project = g.editor.borrow().path.clone().or_else(|| initial.clone());
                report(&g, g.offer_move_to_applications(project.as_deref()));
            }
        });
    }

    gui.ui.run()?;
    Ok(())
}
