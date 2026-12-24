use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// Result of checking whether a target export path is ignored by git.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitIgnoreStatus {
    /// Inside a git working tree and matched by gitignore rules.
    Ignored,
    /// Inside a git working tree and NOT ignored by git.
    NotIgnored,
    /// Outside any git repository, or `git` is unavailable / returned an error.
    NotInRepo,
}

/// Check whether `path` lies inside a git working tree and whether git ignores it.
///
/// Works for target files that do not yet exist by walking up to the nearest
/// existing ancestor directory and passing the remaining relative path to
/// `git check-ignore -q -- <rel_path>`. Gracefully returns `NotInRepo` if `git`
/// is unavailable or fails.
pub fn check_git_ignore(path: &Path) -> GitIgnoreStatus {
    let abs_path = if path.is_absolute() {
        normalize_path(path)
    } else {
        match std::env::current_dir() {
            Ok(cwd) => normalize_path(&cwd.join(path)),
            Err(_) => return GitIgnoreStatus::NotInRepo,
        }
    };

    let (ancestor, rel_target) = find_existing_ancestor_and_rel(&abs_path);
    let Some(ancestor) = ancestor else {
        return GitIgnoreStatus::NotInRepo;
    };

    let inside = Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(&ancestor)
        .output();

    let Ok(inside_out) = inside else {
        return GitIgnoreStatus::NotInRepo;
    };
    if !inside_out.status.success() {
        return GitIgnoreStatus::NotInRepo;
    }
    if String::from_utf8_lossy(&inside_out.stdout).trim() != "true" {
        return GitIgnoreStatus::NotInRepo;
    }

    let check_arg = if rel_target.as_os_str().is_empty() {
        Path::new(".")
    } else {
        rel_target.as_path()
    };

    let check = Command::new("git")
        .args(["check-ignore", "-q", "--"])
        .arg(check_arg)
        .current_dir(&ancestor)
        .output();

    let Ok(check_out) = check else {
        return GitIgnoreStatus::NotInRepo;
    };

    match check_out.status.code() {
        Some(0) => GitIgnoreStatus::Ignored,
        Some(1) => GitIgnoreStatus::NotIgnored,
        _ => GitIgnoreStatus::NotInRepo,
    }
}

fn find_existing_ancestor_and_rel(abs_path: &Path) -> (Option<PathBuf>, PathBuf) {
    let mut current = if abs_path.is_dir() {
        abs_path
    } else {
        match abs_path.parent() {
            Some(p) => p,
            None => return (None, PathBuf::new()),
        }
    };

    let mut suffix_parts: Vec<std::ffi::OsString> = Vec::new();
    if !abs_path.is_dir()
        && let Some(name) = abs_path.file_name()
    {
        suffix_parts.push(name.to_os_string());
    }

    loop {
        if current.is_dir() {
            let mut rel = PathBuf::new();
            for part in suffix_parts.iter().rev() {
                rel.push(part);
            }
            return (Some(current.to_path_buf()), rel);
        }
        if let Some(name) = current.file_name() {
            suffix_parts.push(name.to_os_string());
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent,
            _ => return (None, PathBuf::new()),
        }
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other),
        }
    }
    normalized
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "k8shh_gitignore_{label}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn check_git_ignore_reports_ignored_not_ignored_and_not_in_repo() {
        let outside = temp_test_dir("outside");
        assert_eq!(
            check_git_ignore(&outside.join("secret.json")),
            GitIgnoreStatus::NotInRepo
        );

        let repo = temp_test_dir("repo");
        let init = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&repo)
            .status()
            .expect("git init should run");
        assert!(init.success());

        fs::write(repo.join(".gitignore"), "*.secret.json\nignored_dir/\n").unwrap();

        // Existing and non-existent ignored files.
        assert_eq!(
            check_git_ignore(&repo.join("prod.secret.json")),
            GitIgnoreStatus::Ignored
        );
        assert_eq!(
            check_git_ignore(&repo.join("ignored_dir/nested/export.json")),
            GitIgnoreStatus::Ignored
        );

        // Non-existent unignored file inside repo (and nested non-existent dir).
        assert_eq!(
            check_git_ignore(&repo.join("export.json")),
            GitIgnoreStatus::NotIgnored
        );
        assert_eq!(
            check_git_ignore(&repo.join("new_subdir/export.env")),
            GitIgnoreStatus::NotIgnored
        );

        let _ = fs::remove_dir_all(&outside);
        let _ = fs::remove_dir_all(&repo);
    }
}
