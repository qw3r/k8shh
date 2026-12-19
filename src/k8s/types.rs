use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A single editable secret entry, modeled as one env var (key = value).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Stable id for UI keys and selection (independent of the editable key).
    pub id: String,
    /// Current env var name (left side, editable).
    pub key: String,
    /// Current decoded value (right side, editable). Empty string for binary.
    pub value: String,
    /// The key as loaded from the cluster, or `None` if this entry was newly added.
    pub original_key: Option<String>,
    /// True when the stored value is not valid UTF-8 (or contains a NUL byte).
    pub binary: bool,
    /// Original raw bytes for binary entries, enabling hex/base64 viewing, editing,
    /// and lossless merge-patch restoration/renaming. `None` for UTF-8 text entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_bytes: Option<Vec<u8>>,
}

/// Lightweight reference to a Secret in the selected namespace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretRef {
    pub name: String,
    #[serde(rename = "type")]
    pub secret_type: String,
}

/// Basic context info pulled from the kubeconfig.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextInfo {
    pub name: String,
    pub cluster: String,
    pub user: String,
}

/// Result of mapping a cluster Secret into editable entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSecret {
    pub name: String,
    pub namespace: String,
    pub secret_type: String,
    pub resource_version: Option<String>,
    pub entries: Vec<Entry>,
}

/// A single change between the pristine snapshot and the working copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryChange {
    Added {
        key: String,
        new_value: String,
        binary: bool,
    },
    Removed {
        key: String,
    },
    Changed {
        key: String,
        old_value: String,
        new_value: String,
    },
    Renamed {
        old_key: String,
        key: String,
        value_changed: bool,
        old_value: String,
        new_value: String,
    },
}

/// Optimistic concurrency metadata included in merge patches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchMetadata {
    pub resource_version: String,
}

/// Body for a JSON merge patch against a Secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePatchBody {
    /// Optimistic concurrency precondition (`metadata.resourceVersion`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<PatchMetadata>,
    /// Upserts: server base64-encodes these (added / renamed / changed text keys).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string_data: Option<BTreeMap<String, String>>,
    /// Base64 upserts (for binary keys) and deletions (`None` serializes as `null`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<BTreeMap<String, Option<String>>>,
}

/// A single historical snapshot from `<secret>-backup`'s `BACKUP` JSON array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupSnapshot {
    /// Human-readable timestamp (formatted from ISO-8601 or epoch, or raw string).
    pub backup_time: String,
    /// Sort key (epoch millis if parseable, otherwise 0) for newest-first ordering.
    pub sort_ts: i64,
    /// Decoded entries (sorted by key) decoded from base64 `data` map.
    pub entries: Vec<Entry>,
}

/// Scope when opening the backup modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupScope {
    /// `b`: snapshots involving/changing a specific key.
    Key(String),
    /// `B`: all snapshots of the loaded secret overall.
    Overall,
}
