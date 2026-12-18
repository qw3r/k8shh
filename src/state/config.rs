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

fn config_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("k8shh");
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config")
        .join("k8shh")
}

fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Load config from `~/.config/k8shh/config.toml` (or `$XDG_CONFIG_HOME/k8shh/config.toml`).
/// On first run (missing file) a commented default is written so it's discoverable.
/// Any read/parse error falls back to built-in defaults.
pub fn load_config() -> AppConfig {
    load_config_from(&config_path())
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
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, DEFAULT_CONFIG_TOML);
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
    save_theme_name_to(&config_path(), name);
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
    let replacement = format!("theme = \"{name}\"");
    let mut replaced = false;
    let mut lines: Vec<String> = existing
        .split('\n')
        .map(|line| {
            if !replaced && is_theme_assignment_line(line) {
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

    let _ = fs::write(path, updated);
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
