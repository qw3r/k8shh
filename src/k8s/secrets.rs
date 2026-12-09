use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::types::{Entry, EntryChange, MergePatchBody};

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Result of decoding a Secret value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedValue {
    pub value: String,
    pub binary: bool,
}

/// Generate a process-unique entry id (used for UI keys and selection).
pub fn new_entry_id() -> String {
    let counter = ID_COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("e_{millis:x}_{counter:x}")
}

/// Decode raw Secret bytes. Values that are not valid UTF-8 (or contain a
/// NUL byte) are reported as binary and shown read-only so we never corrupt them.
pub fn decode_secret_bytes(bytes: &[u8]) -> DecodedValue {
    match std::str::from_utf8(bytes) {
        Ok(s) if !s.contains('\0') => DecodedValue {
            value: s.to_string(),
            binary: false,
        },
        _ => DecodedValue {
            value: format!("<binary: {} bytes>", bytes.len()),
            binary: true,
        },
    }
}

/// Decode a base64 Secret value. Values that are not valid UTF-8 (or contain a
/// NUL byte) are reported as binary and shown read-only so we never corrupt them.
pub fn decode_secret_value(base64_str: &str) -> DecodedValue {
    match STANDARD.decode(base64_str) {
        Ok(buf) => decode_secret_bytes(&buf),
        Err(_) => DecodedValue {
            value: "<binary: 0 bytes>".to_string(),
            binary: true,
        },
    }
}

/// Map a Secret's base64 `data` map into sorted, editable entries.
pub fn entries_from_data(data: &BTreeMap<String, String>) -> Vec<Entry> {
    let mut keys: Vec<&String> = data.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let decoded = decode_secret_value(data[key].as_str());
            Entry {
                id: new_entry_id(),
                key: key.clone(),
                value: decoded.value,
                original_key: Some(key.clone()),
                binary: decoded.binary,
            }
        })
        .collect()
}

/// Map a Secret's decoded byte `data` map (from `k8s-openapi` `ByteString`) into sorted, editable entries.
pub fn entries_from_bytes(data: &BTreeMap<String, Vec<u8>>) -> Vec<Entry> {
    let mut keys: Vec<&String> = data.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|key| {
            let decoded = decode_secret_bytes(&data[key]);
            Entry {
                id: new_entry_id(),
                key: key.clone(),
                value: decoded.value,
                original_key: Some(key.clone()),
                binary: decoded.binary,
            }
        })
        .collect()
}

/// Deep clone of entries for an independent working copy.
pub fn clone_entries(entries: &[Entry]) -> Vec<Entry> {
    entries.to_vec()
}

/// A blank, editable entry ready for the user to fill in.
pub fn blank_entry() -> Entry {
    Entry {
        id: new_entry_id(),
        key: String::new(),
        value: String::new(),
        original_key: None,
        binary: false,
    }
}

/// Whether the working copy differs from the pristine snapshot.
/// Binary entries can only be added/removed/renamed, never value-edited.
pub fn is_dirty(original: &[Entry], working: &[Entry]) -> bool {
    !compute_changes(original, working).is_empty()
}

/// Compute a human-readable list of changes between snapshot and working copy.
pub fn compute_changes(original: &[Entry], working: &[Entry]) -> Vec<EntryChange> {
    let original_by_key: HashMap<&str, &Entry> =
        original.iter().map(|e| (e.key.as_str(), e)).collect();
    let mut surviving_original_keys: HashSet<&str> = HashSet::new();
    let mut changes = Vec::new();

    for w in working {
        let Some(orig_key) = w.original_key.as_deref() else {
            changes.push(EntryChange::Added {
                key: w.key.clone(),
                new_value: w.value.clone(),
                binary: w.binary,
            });
            continue;
        };
        surviving_original_keys.insert(orig_key);
        let old_value = original_by_key
            .get(orig_key)
            .map(|o| o.value.as_str())
            .unwrap_or("");
        let renamed = orig_key != w.key;
        // Binary values cannot change in-place; only a rename is meaningful.
        let value_changed = !w.binary && old_value != w.value;
        if renamed {
            changes.push(EntryChange::Renamed {
                old_key: orig_key.to_string(),
                key: w.key.clone(),
                value_changed,
                old_value: old_value.to_string(),
                new_value: w.value.clone(),
            });
        } else if value_changed {
            changes.push(EntryChange::Changed {
                key: w.key.clone(),
                old_value: old_value.to_string(),
                new_value: w.value.clone(),
            });
        }
    }

    for o in original {
        if !surviving_original_keys.contains(o.key.as_str()) {
            changes.push(EntryChange::Removed { key: o.key.clone() });
        }
    }

    changes
}

/// Build a JSON merge patch that touches only changed keys:
/// - upserts (added / renamed-target / value-changed) go in `stringData`
/// - deletions (removed / renamed-source) go in `data` as `null`
/// Binary entries are never re-sent, so they are preserved untouched.
pub fn build_merge_patch(original: &[Entry], working: &[Entry]) -> MergePatchBody {
    let mut string_data: BTreeMap<String, String> = BTreeMap::new();
    let mut data: BTreeMap<String, Option<String>> = BTreeMap::new();
    let original_by_key: HashMap<&str, &Entry> =
        original.iter().map(|e| (e.key.as_str(), e)).collect();
    let mut surviving_original_keys: HashSet<&str> = HashSet::new();

    for w in working {
        if let Some(orig_key) = w.original_key.as_deref() {
            surviving_original_keys.insert(orig_key);
        }
        if w.binary {
            // Cannot safely re-encode binary; only honor a rename by moving the key.
            if let Some(orig_key) = w.original_key.as_deref()
                && orig_key != w.key
            {
                data.insert(orig_key.to_string(), None);
            }
            continue;
        }
        let is_new = w.original_key.is_none();
        let renamed = !is_new && w.original_key.as_deref() != Some(w.key.as_str());
        let old_value = w
            .original_key
            .as_deref()
            .and_then(|k| original_by_key.get(k))
            .map(|o| o.value.as_str());
        let changed = is_new || renamed || old_value != Some(w.value.as_str());
        if changed {
            string_data.insert(w.key.clone(), w.value.clone());
        }
        if renamed && let Some(orig_key) = w.original_key.as_deref() {
            data.insert(orig_key.to_string(), None);
        }
    }

    for o in original {
        if !surviving_original_keys.contains(o.key.as_str()) {
            data.insert(o.key.clone(), None);
        }
    }

    MergePatchBody {
        string_data: (!string_data.is_empty()).then_some(string_data),
        data: (!data.is_empty()).then_some(data),
    }
}

/// Find duplicate keys in the working copy (empty vec means valid).
pub fn find_duplicate_keys(working: &[Entry]) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut dupes_seen: HashSet<String> = HashSet::new();
    let mut dupes = Vec::new();
    for e in working {
        let k = e.key.trim();
        if k.is_empty() {
            continue;
        }
        if !seen.insert(k.to_string()) && dupes_seen.insert(k.to_string()) {
            dupes.push(k.to_string());
        }
    }
    dupes
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn b64(s: &str) -> String {
        STANDARD.encode(s.as_bytes())
    }

    fn snapshot() -> Vec<Entry> {
        let data = BTreeMap::from([
            ("A".to_string(), b64("1")),
            ("B".to_string(), b64("2")),
            ("C".to_string(), b64("3")),
        ]);
        entries_from_data(&data)
    }

    #[test]
    fn decode_secret_value_decodes_utf8_and_flags_binary() {
        assert_eq!(
            decode_secret_value(&b64("hello")),
            DecodedValue {
                value: "hello".to_string(),
                binary: false,
            }
        );
        // 0xff 0xfe is not valid utf-8
        let bin = decode_secret_value(&STANDARD.encode([0xff_u8, 0xfe]));
        assert!(bin.binary);
        assert_eq!(bin.value, "<binary: 2 bytes>");

        // NUL byte is also treated as binary
        let nul = decode_secret_value(&b64("a\0b"));
        assert!(nul.binary);
        assert_eq!(nul.value, "<binary: 3 bytes>");
    }

    #[test]
    fn entries_from_data_sorts_keys_and_snapshots_original_key() {
        let data = BTreeMap::from([("B".to_string(), b64("2")), ("A".to_string(), b64("1"))]);
        let entries = entries_from_data(&data);
        let summary: Vec<(&str, &str, Option<&str>)> = entries
            .iter()
            .map(|e| (e.key.as_str(), e.value.as_str(), e.original_key.as_deref()))
            .collect();
        assert_eq!(
            summary,
            vec![("A", "1", Some("A")), ("B", "2", Some("B"))]
        );
    }

    #[test]
    fn compute_changes_and_is_dirty_detect_add_remove_change_rename() {
        let original = snapshot();
        let mut working = clone_entries(&original);
        // change A
        working[0].value = "one".to_string();
        // rename B -> BB
        working[1].key = "BB".to_string();
        // remove C
        working.remove(2);
        // add D
        working.push(Entry {
            id: "x".to_string(),
            key: "D".to_string(),
            value: "4".to_string(),
            original_key: None,
            binary: false,
        });

        assert!(is_dirty(&original, &working));
        let mut kinds: Vec<&str> = compute_changes(&original, &working)
            .iter()
            .map(|c| match c {
                EntryChange::Added { .. } => "added",
                EntryChange::Removed { .. } => "removed",
                EntryChange::Changed { .. } => "changed",
                EntryChange::Renamed { .. } => "renamed",
            })
            .collect();
        kinds.sort();
        assert_eq!(kinds, vec!["added", "changed", "removed", "renamed"]);
    }

    #[test]
    fn build_merge_patch_upserts_changed_keys_and_nulls_deletions_renames() {
        let original = snapshot();
        let mut working = clone_entries(&original);
        working[0].value = "one".to_string(); // change A
        working[1].key = "BB".to_string(); // rename B -> BB
        working.remove(2); // remove C
        working.push(Entry {
            id: "x".to_string(),
            key: "D".to_string(),
            value: "4".to_string(),
            original_key: None,
            binary: false,
        }); // add D

        let patch = build_merge_patch(&original, &working);
        assert_eq!(
            patch.string_data,
            Some(BTreeMap::from([
                ("A".to_string(), "one".to_string()),
                ("BB".to_string(), "2".to_string()),
                ("D".to_string(), "4".to_string()),
            ]))
        );
        assert_eq!(
            patch.data,
            Some(BTreeMap::from([
                ("B".to_string(), None),
                ("C".to_string(), None),
            ]))
        );

        let serialized = serde_json::to_value(&patch).unwrap();
        assert_eq!(
            serialized,
            json!({
                "stringData": { "A": "one", "BB": "2", "D": "4" },
                "data": { "B": null, "C": null }
            })
        );
    }

    #[test]
    fn build_merge_patch_is_empty_when_nothing_changed() {
        let original = snapshot();
        let patch = build_merge_patch(&original, &clone_entries(&original));
        assert_eq!(patch, MergePatchBody::default());
        assert_eq!(serde_json::to_value(&patch).unwrap(), json!({}));
    }

    #[test]
    fn find_duplicate_keys_reports_collisions_only() {
        let single = entries_from_data(&BTreeMap::from([("A".to_string(), b64("1"))]));
        assert!(find_duplicate_keys(&single).is_empty());

        let dupes = find_duplicate_keys(&[
            Entry {
                id: "1".to_string(),
                key: "A".to_string(),
                value: String::new(),
                original_key: Some("A".to_string()),
                binary: false,
            },
            Entry {
                id: "2".to_string(),
                key: "A".to_string(),
                value: String::new(),
                original_key: None,
                binary: false,
            },
        ]);
        assert_eq!(dupes, vec!["A"]);
    }
}
