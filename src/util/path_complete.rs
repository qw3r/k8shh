use std::fs;
use std::path::Path;

/// Maximum number of autocomplete suggestions returned.
pub const MAX_SUGGESTIONS: usize = 50;

/// A single filename autocomplete suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathSuggestion {
    /// Full path value suitable for populating the input field (directories end with `/`).
    pub path: String,
    /// Display label (basename, suffixed with `/` for directories).
    pub display: String,
    /// Whether this entry is a directory.
    pub is_dir: bool,
}

/// Split an input path into `(dir_prefix, name_prefix)` at the last `/`.
pub fn split_path_prefix(input: &str) -> (&str, &str) {
    match input.rfind('/') {
        Some(idx) => (&input[..=idx], &input[idx + 1..]),
        None => ("", input),
    }
}

/// Expand a leading `~/` (or bare `~`) using the `HOME` environment variable.
pub fn expand_tilde(input: &str) -> String {
    if input == "~" {
        return std::env::var("HOME").unwrap_or_else(|_| input.to_string());
    }
    if let Some(rest) = input.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
    {
        return format!("{home}/{rest}");
    }
    input.to_string()
}

/// Returns true for `.json`, `.env`, and `.env.*` filenames (case-insensitive).
pub fn is_supported_import_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".json")
        || lower == ".env"
        || lower.ends_with(".env")
        || lower.contains(".env.")
}

/// Compute path autocomplete suggestions for the given input string.
///
/// - Splits `input` into `(dir_prefix, name_prefix)`.
/// - Expands a leading `~/` via `HOME`.
/// - Includes dotfiles only when `name_prefix` starts with `.`.
/// - Keeps directories (suffixed with `/`), `.json`, `.env`, and `.env.*` files
///   (plus other regular files when `name_prefix` is non-empty).
/// - Sorts directories first, then lexicographically, capped at [`MAX_SUGGESTIONS`].
/// - Degrades gracefully to an empty list if the directory cannot be read.
pub fn complete_path(input: &str) -> Vec<PathSuggestion> {
    let (dir_prefix, name_prefix) = split_path_prefix(input);
    let search_dir = if dir_prefix.is_empty() {
        ".".to_string()
    } else {
        expand_tilde(dir_prefix)
    };

    complete_path_in_dir(Path::new(&search_dir), dir_prefix, name_prefix)
}

fn complete_path_in_dir(
    search_dir: &Path,
    dir_prefix: &str,
    name_prefix: &str,
) -> Vec<PathSuggestion> {
    let Ok(read_dir) = fs::read_dir(search_dir) else {
        return Vec::new();
    };

    let show_dotfiles = name_prefix.starts_with('.');
    let allow_other_files = !name_prefix.is_empty();
    let mut suggestions = Vec::new();

    for entry in read_dir.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') && !show_dotfiles {
            continue;
        }
        if !name.starts_with(name_prefix) {
            continue;
        }

        let is_dir = entry
            .file_type()
            .map(|t| t.is_dir() || (t.is_symlink() && entry.path().is_dir()))
            .unwrap_or(false);

        if !is_dir && !is_supported_import_filename(&name) && !allow_other_files {
            continue;
        }

        let display = if is_dir {
            format!("{name}/")
        } else {
            name.clone()
        };
        let path = format!("{dir_prefix}{display}");
        suggestions.push(PathSuggestion {
            path,
            display,
            is_dir,
        });
    }

    suggestions.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.display.cmp(&b.display))
    });
    suggestions.truncate(MAX_SUGGESTIONS);
    suggestions
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "k8shh_path_complete_{label}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn split_path_prefix_splits_at_last_slash() {
        assert_eq!(split_path_prefix(""), ("", ""));
        assert_eq!(split_path_prefix("sec"), ("", "sec"));
        assert_eq!(split_path_prefix("dir/"), ("dir/", ""));
        assert_eq!(split_path_prefix("a/b/sec"), ("a/b/", "sec"));
        assert_eq!(split_path_prefix("/abs/file.json"), ("/abs/", "file.json"));
    }

    #[test]
    fn expand_tilde_uses_home() {
        let home = std::env::var("HOME").unwrap_or_default();
        if !home.is_empty() {
            assert_eq!(expand_tilde("~"), home);
            assert_eq!(expand_tilde("~/secrets/"), format!("{home}/secrets/"));
        }
        assert_eq!(expand_tilde("/tmp/foo"), "/tmp/foo");
        assert_eq!(expand_tilde("relative/path"), "relative/path");
    }

    #[test]
    fn autocomplete_filters_dotfiles_supported_files_and_sorts_dirs_first() {
        let dir = temp_test_dir("filter");
        fs::create_dir(dir.join("zebra_dir")).unwrap();
        fs::create_dir(dir.join("alpha_dir")).unwrap();
        fs::create_dir(dir.join(".hidden_dir")).unwrap();
        fs::write(dir.join("secret.json"), "{}").unwrap();
        fs::write(dir.join("prod.env"), "A=1").unwrap();
        fs::write(dir.join(".env"), "A=1").unwrap();
        fs::write(dir.join(".env.local"), "A=1").unwrap();
        fs::write(dir.join(".hidden.json"), "{}").unwrap();
        fs::write(dir.join("notes.txt"), "hello").unwrap();
        fs::write(dir.join("other.yaml"), "a: 1").unwrap();

        let prefix = format!("{}/", dir.display());

        // Empty name_prefix: dirs first, supported non-hidden files only, no dotfiles, no .txt/.yaml.
        let list = complete_path(&prefix);
        let displays: Vec<&str> = list.iter().map(|s| s.display.as_str()).collect();
        assert_eq!(
            displays,
            vec!["alpha_dir/", "zebra_dir/", "prod.env", "secret.json"]
        );
        assert!(list[0].is_dir);
        assert_eq!(list[0].path, format!("{prefix}alpha_dir/"));
        assert!(!list[2].is_dir);

        // Dot prefix: includes dotfiles & hidden dirs.
        let dot_list = complete_path(&format!("{prefix}."));
        let dot_displays: Vec<&str> = dot_list.iter().map(|s| s.display.as_str()).collect();
        assert_eq!(
            dot_displays,
            vec![".hidden_dir/", ".env", ".env.local", ".hidden.json"]
        );

        // Non-empty prefix: includes other regular files matching the prefix.
        let note_list = complete_path(&format!("{prefix}no"));
        let note_displays: Vec<&str> = note_list.iter().map(|s| s.display.as_str()).collect();
        assert_eq!(note_displays, vec!["notes.txt"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn autocomplete_caps_at_max_suggestions_and_handles_missing_dir() {
        let dir = temp_test_dir("cap");
        for i in 0..65 {
            fs::write(dir.join(format!("item_{i:02}.json")), "{}").unwrap();
        }

        let prefix = format!("{}/", dir.display());
        let list = complete_path(&prefix);
        assert_eq!(list.len(), MAX_SUGGESTIONS);

        // Unreadable/non-existent directory degrades gracefully.
        let missing = complete_path(&format!("{}/does_not_exist/", dir.display()));
        assert!(missing.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
