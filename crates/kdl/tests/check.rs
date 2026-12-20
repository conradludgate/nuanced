use std::{fs, process::Command};

#[test]
fn checker_covers_all_models_and_does_not_write() {
    let d = tempfile::tempdir().unwrap();
    let text = r#"nuanced draft-1
model a { component x }
model b { component y }
layout visible model=a
flow failed model=b { step missing }
template service {
    in receive
    example impossible { enter receive; leave nonexistent }
}
migration change {}
canonical change missing
"#;
    let source = d.path().join("system.kdl");
    fs::write(&source, text).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_nuanced-check"))
        .arg(d.path())
        .args([
            "../../example/neon/format",
            "../../example/reactive",
            "../../example/operations",
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    let errors = String::from_utf8(result.stderr).unwrap();
    for detail in [
        "Flow b/failed",
        "unknown edge missing",
        "unknown output nonexistent",
        "empty migration change",
        "Invalid canonical target",
    ] {
        assert!(errors.contains(detail), "{errors}");
    }
    assert_eq!(
        String::from_utf8(result.stdout)
            .unwrap()
            .matches(" OK")
            .count(),
        3
    );
    assert_eq!(fs::read_to_string(source).unwrap(), text);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}
