use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppConfig {
    /// Secret names ending with any of these suffixes are hidden from the picker.
    pub exclude_suffixes: Vec<String>,
    /// Named theme: crush (default) | amber | catppuccin-mocha | tokyo-night | nord | dracula
    pub theme: Option<String>,
    /// Mask secret values in the main table by default (toggleable with `H`).
    pub mask_values: bool,
}

/// Always hidden, regardless of config.
const BUILTIN_EXCLUDE_SUFFIXES: &[&str] = &["-backup"];

const DEFAULT_CONFIG_TOML: &str = r#"# k8shh configuration

# Theme: amber (default) | catppuccin-mocha | tokyo-night | nord | dracula
# theme = "amber"

[secrets]
# Secret names ending with any of these suffixes are hidden from the picker.
# "-backup" is always hidden; entries here are added to that list.
exclude_suffixes = []
"#;

#[derive(Debug, Deserialize, Default)]
struct RawConfig {
    theme: Option<String>,
    mask_values: Option<bool>,
    secrets: Option<RawSecretsConfig>,
}

#[derive(Debug, Deserialize, Default)]
struct RawSecretsConfig {
    exclude_suffixes: Option<Vec<String>>,
}

fn config_dir() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let p = PathBuf::from(xdg.trim());
        if p.is_absolute() {
            return Some(p.join("k8shh"));
        }
    }
    dirs::home_dir().map(|h| h.join(".config").join("k8shh"))
}

fn config_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("config.toml"))
}

/// Create `dir` with `0700` permissions on Unix and write `content` atomically to `path`
/// with `0600` permissions, refusing to follow symlinks.
pub(crate) fn write_private_atomic(path: &std::path::Path, content: &str) -> std::io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(std::io::Error::new(
            ErrorKind::PermissionDenied,
            "refusing to write through symlink",
        ));
    }
    if let Some(parent) = path.parent() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let mut b = fs::DirBuilder::new();
            b.recursive(true).mode(0o700);
            b.create(parent)?;
        }
        #[cfg(not(unix))]
        {
            fs::create_dir_all(parent)?;
        }
    }

    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_name = format!(
        ".{}.tmp.{pid}.{nanos}",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("k8shh")
    );
    let tmp_path = path.with_file_name(tmp_name);

    use std::io::Write;
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp_path)?;
    if let Err(e) = file
        .write_all(content.as_bytes())
        .and_then(|_| file.flush())
    {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    Ok(())
}

/// Load config from `~/.config/k8shh/config.toml` (or `$XDG_CONFIG_HOME/k8shh/config.toml`).
/// On first run (missing file) a commented default is written so it's discoverable.
/// Any read/parse error falls back to built-in defaults.
pub fn load_config() -> AppConfig {
    match config_path() {
        Some(path) => load_config_from(&path),
        None => AppConfig {
            exclude_suffixes: BUILTIN_EXCLUDE_SUFFIXES
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            theme: None,
            mask_values: false,
        },
    }
}

fn load_config_from(path: &PathBuf) -> AppConfig {
    let mut user_suffixes: Vec<String> = Vec::new();
    let mut theme: Option<String> = None;
    let mut mask_values = false;

    match fs::read_to_string(path) {
        Ok(content) => {
            if let Ok(raw) = toml::from_str::<RawConfig>(&content) {
                if let Some(secrets) = raw.secrets
                    && let Some(list) = secrets.exclude_suffixes
                {
                    user_suffixes = list.into_iter().filter(|s| !s.is_empty()).collect();
                }
                if let Some(t) = raw.theme
                    && !t.is_empty()
                {
                    theme = Some(t);
                }
                if let Some(m) = raw.mask_values {
                    mask_values = m;
                }
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            let _ = write_private_atomic(path, DEFAULT_CONFIG_TOML);
        }
        Err(_) => {}
    }

    let mut seen = HashSet::new();
    let mut exclude_suffixes = Vec::new();
    for s in BUILTIN_EXCLUDE_SUFFIXES
        .iter()
        .map(|s| s.to_string())
        .chain(user_suffixes)
    {
        if seen.insert(s.clone()) {
            exclude_suffixes.push(s);
        }
    }

    AppConfig {
        exclude_suffixes,
        theme,
        mask_values,
    }
}

/// Whether a secret name should be hidden per the configured suffixes.
pub fn is_secret_hidden(name: &str, config: &AppConfig) -> bool {
    config
        .exclude_suffixes
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

/// Persist the theme name to `config.toml`, replacing or prepending the `theme` line.
pub fn save_theme_name(name: &str) {
    if let Some(path) = config_path() {
        save_theme_name_to(&path, name);
    }
}

fn is_theme_assignment_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix('#').unwrap_or(trimmed).trim_start();
    let Some(after_key) = rest.strip_prefix("theme") else {
        return false;
    };
    after_key.trim_start().starts_with('=')
}

fn save_theme_name_to(path: &PathBuf, name: &str) {
    let Ok(existing) = fs::read_to_string(path) else {
        return;
    };
    let escaped = serde_json::to_string(name).unwrap_or_else(|_| "\"default\"".to_string());
    let replacement = format!("theme = {escaped}");
    let mut replaced = false;
    let mut in_table = false;
    let mut lines: Vec<String> = existing
        .split('\n')
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && !trimmed.starts_with("[[") {
                in_table = true;
            }
            if !in_table && !replaced && is_theme_assignment_line(line) {
                replaced = true;
                replacement.clone()
            } else {
                line.to_string()
            }
        })
        .collect();

    let updated = if replaced {
        lines.join("\n")
    } else {
        lines.insert(0, String::new());
        lines.insert(0, replacement);
        lines.join("\n")
    };

    let _ = write_private_atomic(path, &updated);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("k8shh_test_{name}_{nanos}"))
    }

    #[test]
    fn load_config_seeds_default_and_includes_builtin_suffix() {
        let dir = temp_path("config_seed");
        let file = dir.join("config.toml");
        let cfg = load_config_from(&file);
        assert_eq!(cfg.exclude_suffixes, vec!["-backup".to_string()]);
        assert_eq!(cfg.theme, None);
        assert!(file.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn load_config_parses_theme_and_suffixes_and_saves_theme() {
        let dir = temp_path("config_parse");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        fs::write(&file, DEFAULT_CONFIG_TOML).unwrap();

        save_theme_name_to(&file, "dracula");
        let cfg = load_config_from(&file);
        assert_eq!(cfg.theme.as_deref(), Some("dracula"));
        assert!(is_secret_hidden("db-backup", &cfg));
        assert!(!is_secret_hidden("db-secret", &cfg));

        fs::write(
            &file,
            "theme = \"nord\"\n[secrets]\nexclude_suffixes = [\"-tmp\", \"-backup\"]\n",
        )
        .unwrap();
        let cfg2 = load_config_from(&file);
        assert_eq!(cfg2.theme.as_deref(), Some("nord"));
        assert_eq!(cfg2.exclude_suffixes, vec!["-backup", "-tmp"]);
        assert!(is_secret_hidden("foo-tmp", &cfg2));

        let _ = fs::remove_dir_all(dir);
    }
}
