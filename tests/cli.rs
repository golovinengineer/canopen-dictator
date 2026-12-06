// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;
use std::process::Command;

#[test]
fn version_flags_print_the_version() {
    let expected = format!("dictator {}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-v", "-V"] {
        let out = Command::new(env!("CARGO_BIN_EXE_dictator"))
            .arg(flag)
            .output()
            .unwrap();
        assert!(out.status.success(), "{flag}: {:?}", out.status);
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{flag}");
        assert!(out.stderr.is_empty(), "{flag}: unexpected stderr");
    }
}

#[test]
fn strict_export_and_check_fail_on_import_warnings() {
    let dir = std::env::temp_dir().join(format!("dictator-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("node.od");
    std::fs::write(
        &input,
        r#"<?xml version="1.0"?>
<!DOCTYPE PyObject SYSTEM "PyObjects.dtd">
<PyObject module="node" class="Node" id="1">
<attr name="ID" type="numeric" value="5" />
<attr name="Dictionary" type="dict" id="2">
  <entry><key type="numeric" value="4097" /><val type="numeric" value="0" /></entry>
</attr>
</PyObject>"#,
    )
    .unwrap();
    let output = dir.join("node.eds");
    let export = |strict: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_dictator"));
        cmd.arg("export").arg(&input);
        if strict {
            cmd.arg("--strict");
        }
        cmd.arg("--eds").arg(&output).output().unwrap()
    };
    let warning = "warning: node id 5 in the file ignored";

    let out = export(true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "--strict: {:?}", out.status);
    assert!(stderr.contains(warning), "--strict: {stderr}");
    assert!(!output.exists(), "--strict wrote {}", output.display());

    let out = export(false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{:?}: {stderr}", out.status);
    assert!(stderr.contains(warning), "{stderr}");
    assert!(output.exists(), "{} not written", output.display());

    let check = |strict: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_dictator"));
        cmd.arg("check").arg(&input);
        if strict {
            cmd.arg("--strict");
        }
        cmd.output().unwrap()
    };
    let out = check(true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "check --strict: {:?}", out.status);
    assert!(stderr.contains(warning), "check --strict: {stderr}");
    let out = check(false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "check: {:?}: {stderr}", out.status);
    assert!(stderr.contains(warning), "check: {stderr}");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_fails_on_values_that_wont_export() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example");
    let check = |project: &Path| {
        Command::new(env!("CARGO_BIN_EXE_dictator"))
            .arg("check")
            .arg(project)
            .output()
            .unwrap()
    };

    let out = check(&examples.join("example.od"));
    assert!(out.status.success(), "{out:?}");

    let dir = std::env::temp_dir().join(format!("dictator-cli-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let project = std::fs::read_to_string(examples.join("example.objdict")).unwrap();
    let project = project.replacen(r#"default = "0x00""#, r#"default = "300""#, 1);
    for name in ["bad.objdict", "bad.objdict.toml"] {
        let bad = dir.join(name);
        std::fs::write(&bad, &project).unwrap();
        let out = check(&bad);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{name}: {:?}", out.status);
        assert!(
            stderr.contains("0x1001: default 300 does not fit UNSIGNED8"),
            "{name}: {stderr}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn export_prefix_replaces_the_node_name() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example/example.od");
    let dir = std::env::temp_dir().join(format!("dictator-cli-prefix-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let c = dir.join("NodeB.c");
    let export = |prefix: &str| {
        Command::new(env!("CARGO_BIN_EXE_dictator"))
            .arg("export")
            .arg(&project)
            .arg("--c")
            .arg(&c)
            .args(["--prefix", prefix])
            .output()
            .unwrap()
    };

    let out = export("NodeB");
    assert!(out.status.success(), "{out:?}");
    let h = std::fs::read_to_string(dir.join("NodeB.h")).unwrap();
    assert!(h.contains("extern CO_Data NodeB_Data;"), "{h}");
    assert!(!h.contains("ExampleDevice"), "{h}");

    let out = export("1Node");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{:?}", out.status);
    assert!(stderr.contains(r#"node name "1Node""#), "{stderr}");
    assert!(stderr.contains("`--prefix`"), "{stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn export_canopennode_writes_c_and_h_named_by_prefix() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example/example.objdict");
    let dir = std::env::temp_dir().join(format!("dictator-cli-canopennode-{}", std::process::id()));
    let export = |file: &str, prefix: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_dictator"))
            .arg("export")
            .arg(&project)
            .arg("--canopennode")
            .arg(dir.join(file))
            .args(prefix)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        (read(file), read(&file.replace(".c", ".h")))
    };

    let (c, h) = export("OD.c", &[]);
    assert!(c.contains("#include \"OD.h\""), "{c}");
    assert!(h.contains("extern OD_ATTR_RAM OD_RAM_t OD_RAM;"), "{h}");
    // Re-exporting an unchanged project gives the same bytes.
    assert_eq!(export("OD.c", &[]), (c, h));

    let (c, h) = export("ODxyz.c", &["--prefix", "ODxyz"]);
    assert!(c.contains("#include \"ODxyz.h\""), "{c}");
    assert!(
        h.contains("extern ODxyz_ATTR_RAM ODxyz_RAM_t ODxyz_RAM;"),
        "{h}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn export_uses_and_overrides_project_setup() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example/example.objdict");
    let dir =
        std::env::temp_dir().join(format!("dictator-cli-export-setup-{}", std::process::id()));
    let project = dir.join("device.objdict");
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = std::fs::read_to_string(source).unwrap();
    for (index, name) in [(0x200D, "Demo unicode string"), (0x200E, "Demo domain")] {
        text = text.replace(
            &format!("[object.0x{index:04X}]\nname = \"{name}\""),
            &format!("[object.0x{index:04X}]\nname = \"{name}\"\ndisabled = true"),
        );
    }
    let marker = text.find("\n[object.").unwrap();
    text.insert_str(
        marker,
        "\n[export]\nstack = \"canopennode\"\nc = \"gen/OD.c\"\neds = \"out.eds\"\ncia_dcf = \"out.dcf\"\n",
    );
    std::fs::write(&project, text).unwrap();

    let run = |args: &[&std::ffi::OsStr]| {
        Command::new(env!("CARGO_BIN_EXE_dictator"))
            .args(args)
            .output()
            .unwrap()
    };
    let out = run(&["export".as_ref(), project.as_ref()]);
    assert!(out.status.success(), "{out:?}");
    assert!(dir.join("gen/OD.c").exists());
    assert!(dir.join("gen/OD.h").exists());
    assert!(dir.join("out.eds").exists());
    assert!(dir.join("out.dcf").exists());
    assert!(
        std::fs::read_to_string(dir.join("gen/OD.c"))
            .unwrap()
            .contains("#include \"OD.h\"")
    );

    std::fs::remove_file(dir.join("out.eds")).unwrap();
    let explicit = dir.join("explicit/OD.c");
    let out = run(&[
        "export".as_ref(),
        project.as_ref(),
        "--c".as_ref(),
        explicit.as_ref(),
    ]);
    assert!(out.status.success(), "{out:?}");
    assert!(explicit.exists());
    assert!(!dir.join("out.eds").exists());
    assert!(
        std::fs::read_to_string(&explicit)
            .unwrap()
            .contains("#include \"OD.h\"")
    );

    let co_stack = dir.join("co/ObjDict.c");
    let out = run(&[
        "export".as_ref(),
        project.as_ref(),
        "--c".as_ref(),
        co_stack.as_ref(),
        "--stack".as_ref(),
        "co_stack".as_ref(),
    ]);
    assert!(out.status.success(), "{out:?}");
    assert!(
        std::fs::read_to_string(&co_stack)
            .unwrap()
            .contains("#include \"ObjDict.h\"")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn format_overrides_the_extension_and_stack_picks_what_c_generates() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example");
    let dir = std::env::temp_dir().join(format!("dictator-cli-format-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&std::ffi::OsStr]| {
        let out = Command::new(env!("CARGO_BIN_EXE_dictator"))
            .args(args)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };

    // The example .od under a name that doesn't say its format.
    let project = dir.join("example.project");
    std::fs::copy(assets.join("example.od"), &project).unwrap();
    assert!(!run(&["check".as_ref(), project.as_ref()]).0);
    let (ok, stderr) = run(&[
        "check".as_ref(),
        project.as_ref(),
        "--format".as_ref(),
        "od".as_ref(),
    ]);
    assert!(ok, "{stderr}");
    let imported = dir.join("example.objdict");
    let (ok, stderr) = run(&[
        "import".as_ref(),
        project.as_ref(),
        imported.as_ref(),
        "--format".as_ref(),
        "od".as_ref(),
    ]);
    assert!(ok, "{stderr}");
    let (ok, stderr) = run(&[
        "check".as_ref(),
        project.as_ref(),
        "--format".as_ref(),
        "xyz".as_ref(),
    ]);
    assert!(!ok);
    assert!(
        stderr.contains("unknown format xyz (supported: toml, xdd, od, dcf, eds)"),
        "{stderr}"
    );

    // --stack canopennode makes --c what --canopennode is.
    let objdict = assets.join("example.objdict");
    let export = |out: &Path, flags: &[&str]| {
        let mut args: Vec<&std::ffi::OsStr> = vec!["export".as_ref(), objdict.as_ref()];
        args.extend(flags.iter().map(std::ffi::OsStr::new));
        args.push(out.as_ref());
        run(&args)
    };
    let (ok, stderr) = export(&dir.join("a/OD.c"), &["--stack", "canopennode", "--c"]);
    assert!(ok, "{stderr}");
    let (ok, stderr) = export(&dir.join("b/OD.c"), &["--canopennode"]);
    assert!(ok, "{stderr}");
    for name in ["OD.c", "OD.h"] {
        let read = |sub: &str| std::fs::read(dir.join(sub).join(name)).unwrap();
        assert_eq!(read("a"), read("b"), "{name}");
    }

    // --stack canfestival makes --c upstream CanFestival C.
    let (ok, stderr) = run(&[
        "export".as_ref(),
        assets.join("example.dcf").as_ref(),
        "--stack".as_ref(),
        "canfestival".as_ref(),
        "--c".as_ref(),
        dir.join("c/ObjDict.c").as_ref(),
    ]);
    assert!(ok, "{stderr}");
    let h = std::fs::read_to_string(dir.join("c/ObjDict.h")).unwrap();
    assert!(h.contains("#include \"canfestival_datatypes.h\""), "{h}");

    let c = dir.join("d/OD.c");
    let (ok, stderr) = export(&c, &["--stack", "cf3", "--c"]);
    assert!(!ok);
    assert!(
        stderr.contains("unknown stack cf3 (supported: co_stack, canopennode, canfestival)"),
        "{stderr}"
    );
    assert!(!c.exists(), "wrote {}", c.display());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn canopennode_defaults_make_a_strict_canopennode_export_pass() {
    let dir = std::env::temp_dir().join(format!("dictator-cli-defaults-{}", std::process::id()));
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example/example.od");
    let project = dir.join("example.objdict");
    let c = dir.join("OD.c");
    let run = |args: &[&std::ffi::OsStr]| {
        let out = Command::new(env!("CARGO_BIN_EXE_dictator"))
            .args(args)
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.success(), text(&out.stdout), text(&out.stderr))
    };
    let export = || {
        run(&[
            "export".as_ref(),
            project.as_ref(),
            "--canopennode".as_ref(),
            c.as_ref(),
            "--strict".as_ref(),
        ])
    };
    let defaults = |path: &Path| run(&["canopennode-defaults".as_ref(), path.as_ref()]);

    assert!(run(&["import".as_ref(), example.as_ref(), project.as_ref()]).0);
    let (ok, _, stderr) = export();
    assert!(!ok);
    assert!(
        stderr.contains(
            "warning: 0x1000 Device Type: no count label; CANopenNode expects NMT (fill in the \
             CANopenNode defaults: canopennode-defaults)"
        ),
        "{stderr}"
    );
    assert!(!c.exists(), "--strict wrote {}", c.display());
    let check = || {
        let stack = ["--stack", "canopennode", "--strict"].map(std::ffi::OsStr::new);
        run(&[&["check".as_ref(), project.as_ref()], &stack[..]].concat()).0
    };
    assert!(!check());

    let (ok, stdout, _) = defaults(&project);
    assert!(ok);
    assert!(
        stdout
            .starts_with("set count label NMT, storage group PERSIST_COMM on 0x1000 Device Type\n"),
        "{stdout}"
    );
    assert!(
        stdout.ends_with(&format!("wrote {}\n", project.display())),
        "{stdout}"
    );
    let (ok, stdout, _) = defaults(&project);
    assert!(ok);
    assert_eq!(
        stdout,
        format!("{}: nothing to fill in\n", project.display())
    );

    let (ok, _, stderr) = export();
    assert!(ok, "{stderr}");
    assert!(!stderr.contains("warning"), "{stderr}");
    assert!(check());

    let mut od = canopen_dictator_core::project::load(&project).unwrap();
    od.objects.remove(&0x1017);
    canopen_dictator_core::project::save(&od, &project).unwrap();
    std::fs::remove_file(&c).unwrap();
    let (ok, _, stderr) = export();
    assert!(!ok);
    assert!(
        stderr.contains(
            "warning: no enabled object has count label HB_PROD; CANopenNode's CANopen.c \
             needs one (0x1017)"
        ),
        "{stderr}"
    );
    assert!(!c.exists(), "--strict wrote {}", c.display());

    let (ok, _, stderr) = defaults(&example);
    assert!(!ok);
    assert!(stderr.contains("is not a project"), "{stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn dictator(args: &[&std::ffi::OsStr]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_dictator"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn readme_block_is_replaced_appended_or_created() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example");
    let dir = std::env::temp_dir().join(format!("dictator-cli-readme-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::copy(examples.join("example.objdict"), dir.join("device.objdict")).unwrap();
    let readme = dir.join("README.md");
    let export = |readme: &Path| {
        dictator(&[
            "export".as_ref(),
            dir.join("device.objdict").as_os_str(),
            "--md".as_ref(),
            dir.join("docs/device.md").as_os_str(),
            "--readme".as_ref(),
            readme.as_os_str(),
        ])
    };
    let block = |link: &str, nl: &str| {
        format!(
            "<!-- dictator:begin device.objdict -->{nl}## Object dictionary{nl}{nl}\
             **Example Device** by Example Vendor: 60 objects. See [{link}]({link}).{nl}\
             <!-- dictator:end device.objdict -->"
        )
    };
    let other = "<!-- dictator:begin other.objdict -->\nold\n<!-- dictator:end other.objdict -->";

    // Created when missing.
    assert!(export(&readme).0);
    let created = std::fs::read_to_string(&readme).unwrap();
    assert_eq!(created, block("docs/device.md", "\n") + "\n");

    // Replaced between its own markers only.
    std::fs::write(
        &readme,
        format!(
            "# Firmware\r\n\r\n<!-- dictator:begin device.objdict -->\r\nold\r\n\
             <!-- dictator:end device.objdict -->\r\nafter\r\n{other}\r\n"
        ),
    )
    .unwrap();
    assert!(export(&readme).0);
    let replaced = std::fs::read(&readme).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&replaced),
        format!(
            "# Firmware\r\n\r\n{}\r\nafter\r\n{other}\r\n",
            block("docs/device.md", "\r\n")
        )
    );
    // Re-running gives the same bytes.
    assert!(export(&readme).0);
    assert_eq!(std::fs::read(&readme).unwrap(), replaced);

    // Appended after one blank line, linking from the README's directory.
    let sub = dir.join("sub/README.md");
    std::fs::write(&sub, "# Sub\n\n\n").unwrap();
    assert!(export(&sub).0);
    assert_eq!(
        std::fs::read_to_string(&sub).unwrap(),
        format!("# Sub\n\n{}\n", block("../docs/device.md", "\n"))
    );

    // A `..` in the README path; a quoted marker isn't a marker.
    let up = dir.join("sub/../README2.md");
    std::fs::write(
        dir.join("README2.md"),
        "Use `<!-- dictator:begin device.objdict -->`.\n",
    )
    .unwrap();
    assert!(export(&up).0);
    assert_eq!(
        std::fs::read_to_string(dir.join("README2.md")).unwrap(),
        format!(
            "Use `<!-- dictator:begin device.objdict -->`.\n\n{}\n",
            block("docs/device.md", "\n")
        )
    );

    // A begin marker without its end is refused, not paired with a later block.
    std::fs::write(
        &sub,
        "# Sub\n<!-- dictator:begin device.objdict -->\nmine\n",
    )
    .unwrap();
    let (ok, stderr) = export(&sub);
    assert!(!ok);
    assert!(stderr.contains("without <!-- dictator:end"), "{stderr}");
    assert!(std::fs::read_to_string(&sub).unwrap().contains("mine"));

    let (ok, stderr) = dictator(&[
        "export".as_ref(),
        dir.join("device.objdict").as_os_str(),
        "--eds".as_ref(),
        dir.join("device.eds").as_os_str(),
        "--readme".as_ref(),
        readme.as_os_str(),
    ]);
    assert!(!ok);
    assert!(stderr.contains("--readme needs --md"), "{stderr}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_fails_on_files_that_would_change_and_writes_nothing() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example/example.objdict");
    let dir = std::env::temp_dir().join(format!("dictator-cli-up-to-date-{}", std::process::id()));
    let (c, h, md, readme) = (
        dir.join("OD.c"),
        dir.join("OD.h"),
        dir.join("example.md"),
        dir.join("README.md"),
    );
    let export = |check: bool| {
        let mut args = vec![
            "export".as_ref(),
            project.as_os_str(),
            "--canopennode".as_ref(),
            c.as_os_str(),
            "--md".as_ref(),
            md.as_os_str(),
            "--readme".as_ref(),
            readme.as_os_str(),
        ];
        if check {
            args.push("--check".as_ref());
        }
        dictator(&args)
    };

    let (ok, stderr) = export(true);
    assert!(!ok);
    assert!(!dir.exists(), "--check wrote into {}", dir.display());
    for file in [&c, &h, &md, &readme] {
        assert!(stderr.contains(&file.display().to_string()), "{stderr}");
    }

    assert!(export(false).0);
    let (ok, stderr) = export(true);
    assert!(ok, "{stderr}");

    std::fs::write(&h, "changed").unwrap();
    let (ok, stderr) = export(true);
    assert!(!ok);
    assert!(stderr.contains(&h.display().to_string()), "{stderr}");
    assert!(!stderr.contains(&c.display().to_string()), "{stderr}");
    assert_eq!(std::fs::read_to_string(&h).unwrap(), "changed");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The docs the GitHub Action job checks in CI.
#[test]
fn example_docs_are_up_to_date() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/example");
    let (ok, stderr) = dictator(&[
        "export".as_ref(),
        examples.join("example.objdict").as_os_str(),
        "--md".as_ref(),
        examples.join("docs/example.md").as_os_str(),
        "--readme".as_ref(),
        examples.join("README.md").as_os_str(),
        "--check".as_ref(),
    ]);
    assert!(ok, "{stderr}");
}
