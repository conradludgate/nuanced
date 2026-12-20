use nuanced_core::Direction;
use nuanced_kdl::Project;
use std::{fs, process::Command};

// r[verify component.uuid]
// r[verify component.identity]
// r[verify repository.identity]
#[test]
fn generated_identity_follows_one_declaration_across_moves_and_renames() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("system.kdl");
    let text = "nuanced draft-1\ntemplate server { component child }\ncomponent a \"Proxy\" template=server   { attributes shard=a }\ncomponent b \"Proxy\" template=server { attributes shard=a }\nlayout main\n";
    fs::write(&path, text).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.save_all().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert!(p.instance_id("a.child").is_err());
    let id = p.instance_id("a").unwrap();
    assert_eq!(id, p.instance_id("a").unwrap());
    assert_eq!(p.history_len(Direction::Undo), 1);
    let suffix = id.strip_prefix("inst_").unwrap();
    assert_eq!(suffix.len(), 26);
    assert!(suffix.as_bytes()[0] <= b'7');
    let value = suffix.bytes().fold(0u128, |acc, b| {
        let index = b"0123456789abcdefghjkmnpqrstvwxyz"
            .iter()
            .position(|&x| x == b)
            .unwrap();
        (acc << 5) | index as u128
    });
    let uuid = uuid::Uuid::from_u128(value);
    assert_eq!(uuid.get_version_num(), 7);
    assert_eq!(uuid.get_variant(), uuid::Variant::RFC4122);
    p.save().unwrap();
    let saved = text.replace("server   {", &format!("server id={id}   {{"));
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    p.step_history(Direction::Undo).unwrap();
    p.save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    p.step_history(Direction::Redo).unwrap();
    p.save().unwrap();
    let (selected, other): (Vec<_>, Vec<_>) = saved.lines().partition(|line| line.contains(&id));
    fs::write(&path, other.join("\n")).unwrap();
    fs::create_dir(d.path().join("region")).unwrap();
    fs::write(
        d.path().join("region/renamed.kdl"),
        format!(
            "nuanced draft-1\n{}\n",
            selected[0]
                .replace("component a ", "component renamed ")
                .replace("shard=a", "shard=c")
        ),
    )
    .unwrap();
    let mut reopened = Project::open(d.path()).unwrap();
    assert_eq!(reopened.instance_id("renamed").unwrap(), id);
    assert!(reopened.model.nodes["b"].persistent_id.is_none());
    assert!(!reopened.dirty());
}

// r[verify repository.git]
#[test]
#[ignore = "requires Git on PATH"]
fn git_checkout_has_only_the_owning_teams_diff() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let git = |args: &[&str]| {
        let result = Command::new("git")
            .current_dir(root)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    };
    git(&["init", "-q"]);
    fs::create_dir(root.join("platform")).unwrap();
    fs::create_dir(root.join("app")).unwrap();
    fs::write(
        root.join("platform/service.kdl"),
        "nuanced draft-1\ntemplate db { in request }\n",
    )
    .unwrap();
    fs::write(
        root.join("app/system.kdl"),
        "nuanced draft-1\ncomponent backend template=db\nlayout main\n",
    )
    .unwrap();
    git(&["add", "platform", "app"]);
    let mut p = Project::open(root).unwrap();
    p.instance_id("backend").unwrap();
    p.save_all().unwrap();
    assert_eq!(git(&["diff", "--name-only"]), "app/system.kdl\n");
    assert_eq!(git(&["ls-files", "--others", "--exclude-standard"]), "");
    assert_eq!(Project::open(root).unwrap().model, p.model);
}
