use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerContextSelection {
    pub namespace: String,
    pub secret: String,
}

/// The remembered selection, restored on the next launch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastSelection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    /// Per-context memory: context name -> { namespace, secret }
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_context: Option<BTreeMap<String, PerContextSelection>>,
}

fn state_file_path() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let p = PathBuf::from(xdg.trim());
        if p.is_absolute() {
            return Some(p.join("k8shh").join("last-selection.json"));
        }
    }
    dirs::home_dir().map(|h| h.join(".config").join("k8shh").join("last-selection.json"))
}

/// Read the remembered selection, or `None` if absent/unreadable.
pub fn load_last_selection() -> Option<LastSelection> {
    load_last_selection_from(&state_file_path()?)
}

fn load_last_selection_from(path: &PathBuf) -> Option<LastSelection> {
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str::<LastSelection>(&content).ok()
}

/// Persist the selection. Also updates the per-context map.
pub fn save_last_selection(selection: &LastSelection) {
    if let Some(path) = state_file_path() {
        save_last_selection_to(&path, selection);
    }
}

fn save_last_selection_to(path: &PathBuf, selection: &LastSelection) {
    let existing = load_last_selection_from(path).unwrap_or_default();
    let mut per_context = existing.per_context.unwrap_or_default();
    if let (Some(ctx), Some(ns), Some(sec)) =
        (&selection.context, &selection.namespace, &selection.secret)
        && !ctx.is_empty()
        && !ns.is_empty()
        && !sec.is_empty()
    {
        per_context.insert(
            ctx.clone(),
            PerContextSelection {
                namespace: ns.clone(),
                secret: sec.clone(),
            },
        );
    }
    let merged = LastSelection {
        context: selection.context.clone(),
        namespace: selection.namespace.clone(),
        secret: selection.secret.clone(),
        per_context: Some(per_context),
    };
    if let Ok(mut json) = serde_json::to_string_pretty(&merged) {
        json.push('\n');
        let _ = super::config::write_private_atomic(path, &json);
    }
}

/// Return the remembered namespace+secret for a specific context, or `None`.
pub fn get_per_context_selection(context: &str) -> Option<PerContextSelection> {
    get_per_context_selection_from(&state_file_path()?, context)
}

fn get_per_context_selection_from(path: &PathBuf, context: &str) -> Option<PerContextSelection> {
    let last = load_last_selection_from(path)?;
    last.per_context?.get(context).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("k8shh_persist_{name}_{nanos}"))
            .join("last-selection.json")
    }

    #[test]
    fn save_and_load_last_selection_preserves_per_context() {
        let file = temp_file("roundtrip");
        assert!(load_last_selection_from(&file).is_none());

        save_last_selection_to(
            &file,
            &LastSelection {
                context: Some("ctx-a".to_string()),
                namespace: Some("ns-1".to_string()),
                secret: Some("sec-1".to_string()),
                per_context: None,
            },
        );
        save_last_selection_to(
            &file,
            &LastSelection {
                context: Some("ctx-b".to_string()),
                namespace: Some("ns-2".to_string()),
                secret: Some("sec-2".to_string()),
                per_context: None,
            },
        );

        let loaded = load_last_selection_from(&file).unwrap();
        assert_eq!(loaded.context.as_deref(), Some("ctx-b"));
        assert_eq!(
            get_per_context_selection_from(&file, "ctx-a"),
            Some(PerContextSelection {
                namespace: "ns-1".to_string(),
                secret: "sec-1".to_string(),
            })
        );
        assert_eq!(
            get_per_context_selection_from(&file, "ctx-b"),
            Some(PerContextSelection {
                namespace: "ns-2".to_string(),
                secret: "sec-2".to_string(),
            })
        );

        let _ = fs::remove_dir_all(file.parent().unwrap());
    }
}
