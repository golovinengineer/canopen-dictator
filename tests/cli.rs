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
