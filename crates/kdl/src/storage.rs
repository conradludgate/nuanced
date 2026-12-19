//! Publish a verified set of files. All text generation and model validation
//! have finished before this layer is allowed to change a project.
use super::*;
use std::io::Write;
use tempfile::{NamedTempFile, TempDir};

type Files = BTreeMap<PathBuf, String>;

const PREFIX: &str = ".nuanced-recovery-";

pub(super) fn recovery_paths(root: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = vec![];
    for item in fs::read_dir(root)? {
        let item = item?;
        if item.file_name().to_string_lossy().starts_with(PREFIX)
            && item.file_type()?.is_dir()
            && item.path().join("PENDING").is_file()
        {
            paths.push(item.path());
        }
    }
    paths.sort();
    Ok(paths)
}

// r[impl workspace.save.recovery]
// A crash can interrupt a sequence of atomic renames. Keep both versions
// available for manual comparison. Never execute recovery data on open.
struct Recovery(Option<TempDir>);

impl Recovery {
    fn prepare<'a>(
        root: &Path,
        paths: impl ExactSizeIterator<Item = &'a PathBuf>,
        old: &Files,
        new: &Files,
    ) -> Result<Self> {
        if paths.len() < 2 {
            return Ok(Self(None));
        }
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder.prefix(PREFIX).tempdir_in(root)?;
        fs::write(dir.path().join(".gitignore"), "*\n")?;
        for path in paths {
            let relative = path.strip_prefix(root)?;
            ensure!(
                relative
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
                "invalid recovery path"
            );
            for (side, files) in [("before", old), ("after", new)] {
                if let Some(data) = files.get(path) {
                    let copy = dir.path().join(side).join(relative);
                    fs::create_dir_all(copy.parent().context("missing recovery directory")?)?;
                    fs::write(copy, data)?;
                }
            }
        }
        fs::write(
            dir.path().join("PENDING"),
            "Compare before and after with your current working tree. Only changed files are included. A missing copy means the file was absent in that version.\n",
        )?;
        Ok(Self(Some(dir)))
    }

    fn keep(&mut self) -> Option<PathBuf> {
        self.0.take().map(TempDir::keep)
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.keep();
        }
        // TempDir cleans up a successful publish or a complete rollback.
    }
}

fn stage(path: &Path, content: Option<&String>, replace: bool) -> Result<Option<NamedTempFile>> {
    let Some(text) = content else { return Ok(None) };
    let mut tmp = NamedTempFile::new_in(path.parent().context("missing parent directory")?)?;
    tmp.write_all(text.as_bytes())?;
    if replace {
        tmp.as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
    }
    Ok(Some(tmp))
}

fn check(path: &Path, expected: Option<&String>) -> Result<()> {
    let matches = match expected {
        Some(old) => fs::symlink_metadata(path)?.is_file() && fs::read(path)? == old.as_bytes(),
        None => !path.try_exists()?,
    };
    ensure!(
        matches,
        "{} changed on disk. Reopen before saving.",
        path.display()
    );
    Ok(())
}

fn install(path: &Path, tmp: Option<NamedTempFile>, expected: Option<&String>) -> Result<()> {
    check(path, expected)?;
    match tmp {
        Some(file) if expected.is_some() => {
            file.persist(path).map_err(|e| e.error)?;
        }
        Some(file) => {
            file.persist_noclobber(path).map_err(|e| e.error)?;
        }
        None => fs::remove_file(path)?,
    }
    Ok(())
}

// r[impl layout.multifile]
pub(super) fn publish(root: &Path, old: &Files, new: &Files) -> Result<()> {
    publish_with(root, old, new, |_| Ok(()))
}

fn publish_with(
    root: &Path,
    old: &Files,
    new: &Files,
    mut before: impl FnMut(&Path) -> Result<()>,
) -> Result<()> {
    let mut paths = vec![];
    super::files(root, &mut paths)?;
    ensure!(
        paths.len() == old.len() && paths.iter().all(|p| old.contains_key(p)),
        "project files changed on disk"
    );
    for (path, text) in old {
        check(path, Some(text))?;
    }

    let mut pending = vec![];
    for path in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        let (previous, next) = (old.get(path), new.get(path));
        if previous == next {
            continue;
        }
        pending.push((
            path,
            stage(path, next, previous.is_some())?,
            stage(path, previous, true)?,
        ));
    }
    // Create dependencies first and remove obsolete generated files last.
    pending.sort_by_key(|(_, tmp, backup)| (tmp.is_none(), backup.is_some()));
    let mut recovery = Recovery::prepare(root, pending.iter().map(|(path, _, _)| *path), old, new)?;
    let mut done = vec![];
    for (path, tmp, backup) in pending {
        if let Err(error) = before(path).and_then(|()| install(path, tmp, old.get(path))) {
            let mut failures = vec![];
            for (changed, backup) in done.into_iter().rev() {
                if let Err(e) = install(changed, backup, new.get(changed)) {
                    failures.push(format!("{}: {e}", changed.display()));
                }
            }
            if failures.is_empty() {
                return Err(error).with_context(|| path.display().to_string());
            }
            let recovery = recovery.keep().context("missing recovery copies")?;
            bail!(
                "{}: {error}. Rollback failed for {}. Compare the copies in {}",
                path.display(),
                failures.join(", "),
                recovery.display()
            );
        }
        done.push((path.as_path(), backup));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    // r[verify layout.multifile]
    #[test]
    fn conflict_after_staging_restores_prior_writes_but_preserves_external_bytes() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.kdl");
        let b = d.path().join("b.kdl");
        let c = d.path().join("new.kdl");
        let old = Files::from([(a.clone(), "a".into()), (b.clone(), "b".into())]);
        for (path, text) in &old {
            fs::write(path, text).unwrap();
        }
        let new = Files::from([
            (a.clone(), "edited".into()),
            (b.clone(), "edit".into()),
            (c.clone(), "extra".into()),
        ]);
        let result = publish_with(d.path(), &old, &new, |path| {
            if path == b {
                assert_eq!(fs::read_to_string(&a)?, "edited");
                assert!(c.exists());
                fs::write(&b, "external")?;
            }
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(a).unwrap(), "a");
        assert_eq!(fs::read_to_string(b).unwrap(), "external");
        assert!(!c.exists());
        assert!(recovery_paths(d.path()).unwrap().is_empty());
    }

    #[test]
    fn rollback_never_clobbers_a_newer_edit() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.kdl");
        let b = d.path().join("b.kdl");
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let old = Files::from([(a.clone(), "a".into()), (b.clone(), "b".into())]);
        let new = Files::from([(a.clone(), "edited".into())]);
        let result = publish_with(d.path(), &old, &new, |path| {
            if path == b {
                fs::write(&a, "newer")?;
                bail!("simulated failure")
            }
            Ok(())
        });
        assert!(result.unwrap_err().to_string().contains("Rollback failed"));
        let paths = recovery_paths(d.path()).unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(
            fs::read_to_string(paths[0].join("before/a.kdl")).unwrap(),
            "a"
        );
        assert_eq!(
            fs::read_to_string(paths[0].join("after/a.kdl")).unwrap(),
            "edited"
        );
        assert_eq!(fs::read_to_string(a).unwrap(), "newer");
        assert_eq!(fs::read_to_string(b).unwrap(), "b");
    }

    // r[verify workspace.save.recovery]
    #[test]
    fn interrupted_publish_keeps_relative_paths_and_open_never_writes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("views")).unwrap();
        let a = root.join("system.kdl");
        let b = root.join("views/review.kdl");
        let first = "nuanced draft-1\ncomponent a\n";
        let second = "nuanced draft-1\ncomponent a\ncomponent b\n";
        let old = Files::from([
            (a.clone(), first.into()),
            (b.clone(), "nuanced draft-1\nlayout review\n".into()),
        ]);
        let new = Files::from([
            (a.clone(), second.into()),
            (
                b.clone(),
                "nuanced draft-1\nlayout review { place b 10 10 }\n".into(),
            ),
        ]);
        for (path, data) in &old {
            fs::write(path, data).unwrap();
        }
        let interrupted = std::panic::catch_unwind(|| {
            publish_with(root, &old, &new, |path| {
                if path == b {
                    panic!("simulated process interruption");
                }
                Ok(())
            })
            .unwrap();
        });
        assert!(interrupted.is_err());
        let project = Project::open(root).unwrap();
        let paths = project.recovery_paths();
        assert_eq!(paths.len(), 1);
        let copy = &paths[0];
        assert_eq!(
            fs::read_to_string(copy.join("before/system.kdl")).unwrap(),
            first
        );
        assert_eq!(
            fs::read_to_string(copy.join("after/views/review.kdl")).unwrap(),
            new[&b]
        );
        assert_eq!(fs::read_to_string(&a).unwrap(), second);
        assert_eq!(fs::read_to_string(&b).unwrap(), old[&b]);
        assert!(project.model.nodes.contains_key("b"));
        assert!(project.layout.places.is_empty());
        assert!(copy.join("PENDING").exists());
    }

    #[test]
    fn normal_publish_removes_recovery_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let new = Files::from([
            (root.join("one.kdl"), "1".into()),
            (root.join("two.kdl"), "2".into()),
        ]);
        publish(root, &Files::default(), &new).unwrap();
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }
}
