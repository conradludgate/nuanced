//! Publish a verified set of files. All text generation and model validation
//! have finished before this layer is allowed to change a project.
use super::*;
use std::io::Write;
use tempfile::NamedTempFile;

type Files = BTreeMap<PathBuf, String>;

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
            bail!(
                "{}: {error}. Rollback failed for {}",
                path.display(),
                failures.join(", ")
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
        assert_eq!(fs::read_to_string(a).unwrap(), "newer");
        assert_eq!(fs::read_to_string(b).unwrap(), "b");
    }
}
