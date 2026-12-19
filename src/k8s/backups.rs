use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Local, Utc};
use serde::Deserialize;

use super::secrets::{decode_secret_value, new_entry_id};
use super::types::{BackupSnapshot, Entry, EntryChange};

/// Defensive caps for untrusted `<secret>-backup` JSON payloads.
const MAX_BACKUP_JSON_BYTES: usize = 16 * 1024 * 1024;
const MAX_BACKUP_SNAPSHOTS: usize = 500;

#[derive(Debug, Deserialize)]
struct RawBackupItem {
    #[serde(default)]
    data: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(rename = "backupTime", default)]
    backup_time: serde_json::Value,
}

/// How a key changed at a specific historical backup snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyChangeKind {
    Added,
    Modified,
    Removed,
}

/// A single historical snapshot point where a specific key changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBackupPoint {
    /// Index into the newest-first `snapshots` slice.
    pub snapshot_index: usize,
    pub backup_time: String,
    pub kind: KeyChangeKind,
    /// Value at this snapshot, or `None` if removed at this snapshot.
    pub value: Option<String>,
    pub binary: bool,
    pub raw_bytes: Option<Vec<u8>>,
}

fn parse_backup_time(val: &serde_json::Value) -> (String, i64) {
    match val {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
                let local = dt.with_timezone(&Local);
                return (
                    local.format("%Y-%m-%d %H:%M:%S").to_string(),
                    dt.timestamp_millis(),
                );
            }
            if let Ok(num) = trimmed.parse::<i64>() {
                return format_epoch(num);
            }
            (trimmed.to_string(), 0)
        }
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                format_epoch(i)
            } else if let Some(f) = n.as_f64()
                && f.is_finite()
                && f >= (i64::MIN as f64)
                && f <= (i64::MAX as f64)
            {
                format_epoch(f as i64)
            } else {
                (n.to_string(), 0)
            }
        }
        serde_json::Value::Null => ("unknown".to_string(), 0),
        other => (
            crate::util::text::truncate_display(&other.to_string(), 64),
            0,
        ),
    }
}

fn format_epoch(raw: i64) -> (String, i64) {
    // Heuristic: values >= 1e12 are epoch milliseconds, otherwise epoch seconds.
    // Use unsigned_abs() to avoid i64::MIN overflow panic.
    let (millis, dt_opt) = if raw.unsigned_abs() >= 1_000_000_000_000 {
        (raw, DateTime::<Utc>::from_timestamp_millis(raw))
    } else {
        (
            raw.saturating_mul(1000),
            DateTime::<Utc>::from_timestamp(raw, 0),
        )
    };
    match dt_opt {
        Some(dt) => {
            let local = dt.with_timezone(&Local);
            (local.format("%Y-%m-%d %H:%M:%S").to_string(), millis)
        }
        None => (raw.to_string(), millis),
    }
}

fn entries_from_backup_map(data: &BTreeMap<String, serde_json::Value>) -> Vec<Entry> {
    let mut keys: Vec<&String> = data.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let decoded = match &data[key] {
                serde_json::Value::String(s) => decode_secret_value(s),
                serde_json::Value::Number(n) => super::secrets::DecodedValue {
                    value: n.to_string(),
                    binary: false,
                    raw_bytes: None,
                },
                serde_json::Value::Bool(b) => super::secrets::DecodedValue {
                    value: b.to_string(),
                    binary: false,
                    raw_bytes: None,
                },
                serde_json::Value::Null => super::secrets::DecodedValue {
                    value: String::new(),
                    binary: false,
                    raw_bytes: None,
                },
                other => super::secrets::DecodedValue {
                    value: other.to_string(),
                    binary: false,
                    raw_bytes: None,
                },
            };
            Entry {
                id: new_entry_id(),
                key: key.clone(),
                value: decoded.value,
                original_key: Some(key.clone()),
                binary: decoded.binary,
                raw_bytes: decoded.raw_bytes,
            }
        })
        .collect()
}

/// Parse `<secret>-backup`'s `BACKUP` JSON array into newest-first `BackupSnapshot`s.
/// Every string value in `item.data` is decoded from base64 (matching Kubernetes `Secret.data`),
/// while raw JSON numbers/booleans are preserved as UTF-8 text.
pub fn parse_backup_json(json_bytes: &[u8]) -> anyhow::Result<Vec<BackupSnapshot>> {
    if json_bytes.len() > MAX_BACKUP_JSON_BYTES {
        anyhow::bail!(
            "backup payload too large ({} bytes, max {} bytes)",
            json_bytes.len(),
            MAX_BACKUP_JSON_BYTES
        );
    }
    let mut raw_items: Vec<RawBackupItem> = serde_json::from_slice(json_bytes)?;
    if raw_items.len() > MAX_BACKUP_SNAPSHOTS {
        let drop_count = raw_items.len() - MAX_BACKUP_SNAPSHOTS;
        raw_items.drain(0..drop_count);
    }
    let mut indexed: Vec<(usize, BackupSnapshot)> = raw_items
        .into_iter()
        .enumerate()
        .map(|(idx, item)| {
            let (backup_time, sort_ts) = parse_backup_time(&item.backup_time);
            let data = item.data.unwrap_or_default();
            let entries = entries_from_backup_map(&data);
            (
                idx,
                BackupSnapshot {
                    backup_time,
                    sort_ts,
                    entries,
                },
            )
        })
        .collect();

    // Sort newest-first; on equal timestamps preserve reverse original order
    // (assuming backups are appended chronologically).
    indexed
        .sort_by(|(idx_a, a), (idx_b, b)| b.sort_ts.cmp(&a.sort_ts).then_with(|| idx_b.cmp(idx_a)));

    Ok(indexed.into_iter().map(|(_, s)| s).collect())
}

/// Filter newest-first `snapshots` down to points where `key` changed (added,
/// modified, or removed) chronologically, returned newest-first.
pub fn filter_snapshots_for_key(snapshots: &[BackupSnapshot], key: &str) -> Vec<KeyBackupPoint> {
    let mut points = Vec::new();
    let mut prev: Option<(String, bool, Option<Vec<u8>>)> = None;

    // Walk oldest -> newest (reverse of newest-first `snapshots`).
    for (idx, snap) in snapshots.iter().enumerate().rev() {
        let cur = snap
            .entries
            .iter()
            .find(|e| e.key == key)
            .map(|e| (e.value.clone(), e.binary, e.raw_bytes.clone()));

        match (&prev, &cur) {
            (None, None) => {}
            (None, Some((val, bin, raw))) => {
                points.push(KeyBackupPoint {
                    snapshot_index: idx,
                    backup_time: snap.backup_time.clone(),
                    kind: KeyChangeKind::Added,
                    value: Some(val.clone()),
                    binary: *bin,
                    raw_bytes: raw.clone(),
                });
            }
            (Some(_), None) => {
                points.push(KeyBackupPoint {
                    snapshot_index: idx,
                    backup_time: snap.backup_time.clone(),
                    kind: KeyChangeKind::Removed,
                    value: None,
                    binary: false,
                    raw_bytes: None,
                });
            }
            (Some((old_val, old_bin, old_raw)), Some((new_val, new_bin, new_raw)))
                if old_val != new_val || old_bin != new_bin || old_raw != new_raw =>
            {
                points.push(KeyBackupPoint {
                    snapshot_index: idx,
                    backup_time: snap.backup_time.clone(),
                    kind: KeyChangeKind::Modified,
                    value: Some(new_val.clone()),
                    binary: *new_bin,
                    raw_bytes: new_raw.clone(),
                });
            }
            (Some(_), Some(_)) => {}
        }

        prev = cur;
    }

    // Reverse back to newest-first.
    points.reverse();
    points
}

/// Materialize a backup snapshot as working-copy `Entry` items, preserving
/// `original_key` for keys that exist in `original` so `build_merge_patch`
/// computes the minimal patch against the cluster.
pub fn materialize_snapshot_entries(snapshot: &BackupSnapshot, original: &[Entry]) -> Vec<Entry> {
    let original_keys: HashSet<&str> = original.iter().map(|e| e.key.as_str()).collect();
    snapshot
        .entries
        .iter()
        .map(|e| Entry {
            id: new_entry_id(),
            key: e.key.clone(),
            value: e.value.clone(),
            original_key: if original_keys.contains(e.key.as_str()) {
                Some(e.key.clone())
            } else {
                None
            },
            binary: e.binary,
            raw_bytes: e.raw_bytes.clone(),
        })
        .collect()
}

/// Compute what restoring `snapshot_entries` would change relative to `current_working`:
/// - `Added`: key exists in backup, missing in current
/// - `Changed`: key exists in both with different value (`old_value` = current, `new_value` = backup)
/// - `Removed`: key exists in current, missing in backup
pub fn compute_backup_diff(
    current_working: &[Entry],
    snapshot_entries: &[Entry],
) -> Vec<EntryChange> {
    let cur_map: HashMap<&str, &Entry> = current_working
        .iter()
        .map(|e| (e.key.as_str(), e))
        .collect();
    let snap_map: HashMap<&str, &Entry> = snapshot_entries
        .iter()
        .map(|e| (e.key.as_str(), e))
        .collect();

    let mut all_keys: Vec<&str> = cur_map.keys().chain(snap_map.keys()).copied().collect();
    all_keys.sort();
    all_keys.dedup();

    let mut changes = Vec::new();
    for k in all_keys {
        match (cur_map.get(k), snap_map.get(k)) {
            (None, Some(s)) => {
                changes.push(EntryChange::Added {
                    key: s.key.clone(),
                    new_value: s.value.clone(),
                    binary: s.binary,
                });
            }
            (Some(c), None) => {
                changes.push(EntryChange::Removed { key: c.key.clone() });
            }
            (Some(c), Some(s))
                if c.binary != s.binary
                    || (s.binary && c.raw_bytes != s.raw_bytes)
                    || (!s.binary && c.value != s.value) =>
            {
                changes.push(EntryChange::Changed {
                    key: s.key.clone(),
                    old_value: c.value.clone(),
                    new_value: s.value.clone(),
                });
            }
            _ => {}
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    use super::*;
    use crate::k8s::secrets::{build_merge_patch, entries_from_data};

    fn b64(s: &str) -> String {
        STANDARD.encode(s.as_bytes())
    }

    #[test]
    fn parse_backup_json_decodes_base64_and_sorts_newest_first() {
        let json = serde_json::json!([
            {
                "backupTime": "2026-01-01T10:00:00Z",
                "data": { "A": b64("old"), "B": b64("stay") }
            },
            {
                "backupTime": "2026-01-02T12:30:00Z",
                "data": { "A": b64("new"), "C": b64("added") }
            }
        ]);
        let snaps = parse_backup_json(json.to_string().as_bytes()).unwrap();
        assert_eq!(snaps.len(), 2);
        assert!(snaps[0].sort_ts > snaps[1].sort_ts);
        assert_eq!(snaps[0].entries[0].key, "A");
        assert_eq!(snaps[0].entries[0].value, "new");
        assert_eq!(snaps[1].entries[0].value, "old");
    }

    #[test]
    fn parse_backup_json_handles_epoch_timestamps() {
        let json = serde_json::json!([
            { "backupTime": 1700000000, "data": { "K": b64("1") } },
            { "backupTime": 1700003600000i64, "data": { "K": b64("2") } }
        ]);
        let snaps = parse_backup_json(json.to_string().as_bytes()).unwrap();
        assert_eq!(snaps.len(), 2);
        assert_eq!(snaps[0].entries[0].value, "2");
        assert_eq!(snaps[1].entries[0].value, "1");
    }

    #[test]
    fn filter_snapshots_for_key_deduplicates_unchanged_snapshots() {
        let json = serde_json::json!([
            { "backupTime": "2026-01-01T01:00:00Z", "data": { "A": b64("1"), "X": b64("x1") } },
            { "backupTime": "2026-01-01T02:00:00Z", "data": { "A": b64("1"), "X": b64("x2") } },
            { "backupTime": "2026-01-01T03:00:00Z", "data": { "A": b64("2"), "X": b64("x2") } },
            { "backupTime": "2026-01-01T04:00:00Z", "data": { "X": b64("x3") } }
        ]);
        let snaps = parse_backup_json(json.to_string().as_bytes()).unwrap();
        let points = filter_snapshots_for_key(&snaps, "A");
        assert_eq!(points.len(), 3);
        // Newest-first: Removed (t4), Modified (t3), Added (t1); t2 skipped since A stayed "1".
        assert_eq!(points[0].kind, KeyChangeKind::Removed);
        assert_eq!(points[0].value, None);
        assert_eq!(points[1].kind, KeyChangeKind::Modified);
        assert_eq!(points[1].value.as_deref(), Some("2"));
        assert_eq!(points[2].kind, KeyChangeKind::Added);
        assert_eq!(points[2].value.as_deref(), Some("1"));
    }

    #[test]
    fn materialize_and_merge_patch_produce_minimal_diff() {
        let mut orig_data = BTreeMap::new();
        orig_data.insert("A".to_string(), b64("cur_a"));
        orig_data.insert("B".to_string(), b64("same_b"));
        orig_data.insert("C".to_string(), b64("only_in_cur"));
        let original = entries_from_data(&orig_data);

        let json = serde_json::json!([
            {
                "backupTime": "2026-01-01T00:00:00Z",
                "data": { "A": b64("old_a"), "B": b64("same_b"), "D": b64("from_backup") }
            }
        ]);
        let snaps = parse_backup_json(json.to_string().as_bytes()).unwrap();
        let working = materialize_snapshot_entries(&snaps[0], &original);

        let patch = build_merge_patch(&original, &working);
        let mut expected_upserts = BTreeMap::new();
        expected_upserts.insert("A".to_string(), "old_a".to_string());
        expected_upserts.insert("D".to_string(), "from_backup".to_string());
        assert_eq!(patch.string_data, Some(expected_upserts));

        let mut expected_deletes = BTreeMap::new();
        expected_deletes.insert("C".to_string(), None);
        assert_eq!(patch.data, Some(expected_deletes));
    }

    #[test]
    fn compute_backup_diff_detects_added_changed_removed() {
        let mut cur_data = BTreeMap::new();
        cur_data.insert("A".to_string(), b64("1"));
        cur_data.insert("B".to_string(), b64("2"));
        cur_data.insert("C".to_string(), b64("3"));
        let cur = entries_from_data(&cur_data);

        let mut snap_data = BTreeMap::new();
        snap_data.insert("A".to_string(), b64("1"));
        snap_data.insert("B".to_string(), b64("20"));
        snap_data.insert("D".to_string(), b64("4"));
        let snap = entries_from_data(&snap_data);

        let diff = compute_backup_diff(&cur, &snap);
        assert_eq!(diff.len(), 3);
        assert!(matches!(
            &diff[0],
            EntryChange::Changed { key, old_value, new_value }
                if key == "B" && old_value == "2" && new_value == "20"
        ));
        assert!(matches!(&diff[1], EntryChange::Removed { key } if key == "C"));
        assert!(matches!(
            &diff[2],
            EntryChange::Added { key, new_value, .. } if key == "D" && new_value == "4"
        ));
    }

    #[test]
    fn parse_backup_json_handles_i64_min_and_numeric_values() {
        let json = serde_json::json!([
            {
                "backupTime": -9223372036854775808_i64,
                "data": {
                    "PORT": 8080,
                    "UNPADDED_NUM": "12345",
                    "FLAG": true
                }
            }
        ]);
        let snaps = parse_backup_json(&serde_json::to_vec(&json).unwrap()).unwrap();
        assert_eq!(snaps.len(), 1);
        let port = snaps[0].entries.iter().find(|e| e.key == "PORT").unwrap();
        assert!(!port.binary);
        assert_eq!(port.value, "8080");
        let unpadded = snaps[0]
            .entries
            .iter()
            .find(|e| e.key == "UNPADDED_NUM")
            .unwrap();
        assert!(!unpadded.binary);
        assert_eq!(unpadded.value, "12345");
    }
}
