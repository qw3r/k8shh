use std::collections::BTreeMap;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::{SecondsFormat, Utc};
use serde_json::json;

use crate::state::store::RestartStatus;

use super::secrets::entries_from_bytes;
use super::types::{ContextInfo, LoadedSecret, MergePatchBody, SecretRef};

#[derive(Debug, Clone)]
struct MockSecret {
    secret_type: String,
    resource_version: u64,
    data: BTreeMap<String, Vec<u8>>,
}

#[derive(Debug, Clone)]
struct MockNamespace {
    secrets: BTreeMap<String, MockSecret>,
    /// Secret name -> dependent deployment names.
    deployments_by_secret: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone)]
struct MockContext {
    info: ContextInfo,
    default_namespace: Option<String>,
    namespaces: BTreeMap<String, MockNamespace>,
}

/// In-memory Kubernetes backend for fast offline development and testing.
/// Patching a secret automatically appends a new snapshot to `<secret>-backup`,
/// mimicking the cluster's secret backup controller.
pub struct MockK8sClient {
    contexts: BTreeMap<String, MockContext>,
    current_context: String,
}

fn b64(s: &str) -> String {
    STANDARD.encode(s.as_bytes())
}

fn bytes_map(pairs: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), v.to_vec()))
        .collect()
}

fn backup_secret_from_snapshots(snapshots: serde_json::Value) -> MockSecret {
    let mut data = BTreeMap::new();
    data.insert("BACKUP".to_string(), snapshots.to_string().into_bytes());
    MockSecret {
        secret_type: "Opaque".to_string(),
        resource_version: 100,
        data,
    }
}

impl Default for MockK8sClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MockK8sClient {
    pub fn new() -> Self {
        let mut contexts = BTreeMap::new();

        // --- Context 1: mock-staging (default) ---
        let mut staging_namespaces = BTreeMap::new();

        // Namespace: storefront
        let mut app_secrets = BTreeMap::new();
        let feature_flags_v1 = r#"{"darkMode":false,"recommendations":{"enabled":true,"limit":5}}"#;
        let feature_flags_v2 =
            r#"{"darkMode":true,"recommendations":{"enabled":true,"limit":10},"betaSearch":false}"#;
        let feature_flags_v3 =
            r#"{"darkMode":true,"recommendations":{"enabled":true,"limit":25},"betaSearch":true}"#;

        app_secrets.insert(
            "storefront".to_string(),
            MockSecret {
                secret_type: "Opaque".to_string(),
                resource_version: 42,
                data: bytes_map(&[
                    ("API_KEY", b"ak_mock_9f8e7d6c5b4a"),
                    ("APP_ENV", b"staging"),
                    (
                        "DATABASE_URL",
                        b"postgres://app:s3cr3t@db.example.test:5432/appdb",
                    ),
                    (
                        "ESCHER_KEY_POOL",
                        br#"[{"keyId":"billing_storefront_v1","secret":"escher_super_secret_key","acceptOnly":0}]"#,
                    ),
                    ("FEATURE_FLAGS", feature_flags_v3.as_bytes()),
                    ("FLIPPER_CHECKOUT_TOKEN_V2", b"*,-1042,-2088"),
                    ("FLIPPER_NEW_SEARCH", b"101,205,4096"),
                    ("LOG_LEVEL", b"warn"),
                    ("MAX_CONCURRENCY", b"32"),
                    ("TLS_RAW_KEY", &[0xff, 0xfe, 0x00, 0x10, 0x20]),
                ]),
            },
        );

        let app_backups = json!([
            {
                "backupTime": "2026-12-10T09:15:00Z",
                "data": {
                    "APP_ENV": b64("staging"),
                    "DATABASE_URL": b64("postgres://app:oldpass@db.example.test:5432/appdb"),
                    "LEGACY_TOKEN": b64("tok_legacy_001"),
                    "LOG_LEVEL": b64("info")
                }
            },
            {
                "backupTime": "2026-12-12T14:30:00Z",
                "data": {
                    "APP_ENV": b64("staging"),
                    "DATABASE_URL": b64("postgres://app:oldpass@db.example.test:5432/appdb"),
                    "FEATURE_FLAGS": b64(feature_flags_v1),
                    "LEGACY_TOKEN": b64("tok_legacy_001"),
                    "LOG_LEVEL": b64("debug")
                }
            },
            {
                "backupTime": "2026-12-14T18:45:00Z",
                "data": {
                    "APP_ENV": b64("staging"),
                    "DATABASE_URL": b64("postgres://app:s3cr3t@db.example.test:5432/appdb"),
                    "FEATURE_FLAGS": b64(feature_flags_v2),
                    "LEGACY_TOKEN": b64("tok_legacy_001"),
                    "LOG_LEVEL": b64("debug"),
                    "MAX_CONCURRENCY": b64("16")
                }
            },
            {
                "backupTime": "2026-12-16T11:20:00Z",
                "data": {
                    "APP_ENV": b64("staging"),
                    "DATABASE_URL": b64("postgres://app:s3cr3t@db.example.test:5432/appdb"),
                    "FEATURE_FLAGS": b64(feature_flags_v2),
                    "LOG_LEVEL": b64("info"),
                    "MAX_CONCURRENCY": b64("32")
                }
            },
            {
                "backupTime": "2026-12-18T08:05:00Z",
                "data": {
                    "APP_ENV": b64("staging"),
                    "DATABASE_URL": b64("postgres://app:s3cr3t@db.example.test:5432/appdb"),
                    "FEATURE_FLAGS": b64(feature_flags_v3),
                    "LOG_LEVEL": b64("warn"),
                    "MAX_CONCURRENCY": b64("32")
                }
            }
        ]);
        app_secrets.insert(
            "storefront-backup".to_string(),
            backup_secret_from_snapshots(app_backups),
        );

        app_secrets.insert(
            "no-backup-secret".to_string(),
            MockSecret {
                secret_type: "Opaque".to_string(),
                resource_version: 3,
                data: bytes_map(&[("API_KEY", b"demo-key-12345"), ("REGION", b"eu-west-1")]),
            },
        );

        let mut app_deps = BTreeMap::new();
        app_deps.insert(
            "storefront".to_string(),
            vec![
                "storefront-api".to_string(),
                "storefront-worker".to_string(),
            ],
        );

        staging_namespaces.insert(
            "storefront".to_string(),
            MockNamespace {
                secrets: app_secrets,
                deployments_by_secret: app_deps,
            },
        );

        // Namespace: payments
        let mut pay_secrets = BTreeMap::new();
        pay_secrets.insert(
            "payments-api".to_string(),
            MockSecret {
                secret_type: "Opaque".to_string(),
                resource_version: 12,
                data: bytes_map(&[
                    ("STRIPE_KEY", b"sk_test_mock_987654321"),
                    ("WEBHOOK_SECRET", b"whsec_mock_abcdef"),
                    ("RETRY_POLICY", br#"{"maxAttempts":3,"backoffMs":250}"#),
                ]),
            },
        );
        pay_secrets.insert(
            "payments-api-backup".to_string(),
            backup_secret_from_snapshots(json!([
                {
                    "backupTime": "2026-12-15T10:00:00Z",
                    "data": {
                        "STRIPE_KEY": b64("sk_test_mock_111111111"),
                        "WEBHOOK_SECRET": b64("whsec_mock_old")
                    }
                },
                {
                    "backupTime": "2026-12-17T16:00:00Z",
                    "data": {
                        "STRIPE_KEY": b64("sk_test_mock_987654321"),
                        "WEBHOOK_SECRET": b64("whsec_mock_abcdef"),
                        "RETRY_POLICY": b64(r#"{"maxAttempts":3,"backoffMs":250}"#)
                    }
                }
            ])),
        );
        let mut pay_deps = BTreeMap::new();
        pay_deps.insert(
            "payments-api".to_string(),
            vec!["payments-gateway".to_string()],
        );
        staging_namespaces.insert(
            "payments".to_string(),
            MockNamespace {
                secrets: pay_secrets,
                deployments_by_secret: pay_deps,
            },
        );

        contexts.insert(
            "mock-staging".to_string(),
            MockContext {
                info: ContextInfo {
                    name: "mock-staging".to_string(),
                    cluster: "mock-cluster-staging".to_string(),
                    user: "mock-dev".to_string(),
                },
                default_namespace: Some("storefront".to_string()),
                namespaces: staging_namespaces,
            },
        );

        // --- Context 2: mock-prod ---
        let mut prod_namespaces = BTreeMap::new();
        let mut prod_secrets = BTreeMap::new();
        prod_secrets.insert(
            "core-config".to_string(),
            MockSecret {
                secret_type: "Opaque".to_string(),
                resource_version: 88,
                data: bytes_map(&[
                    ("APP_ENV", b"production"),
                    ("CACHE_TTL_SEC", b"600"),
                    ("SENTRY_DSN", b"https://public@sentry.example.com/1"),
                ]),
            },
        );
        prod_namespaces.insert(
            "core".to_string(),
            MockNamespace {
                secrets: prod_secrets,
                deployments_by_secret: BTreeMap::new(),
            },
        );
        contexts.insert(
            "mock-prod".to_string(),
            MockContext {
                info: ContextInfo {
                    name: "mock-prod".to_string(),
                    cluster: "mock-cluster-prod".to_string(),
                    user: "mock-ops".to_string(),
                },
                default_namespace: Some("core".to_string()),
                namespaces: prod_namespaces,
            },
        );

        Self {
            contexts,
            current_context: "mock-staging".to_string(),
        }
    }

    pub fn list_contexts(&self) -> Vec<ContextInfo> {
        self.contexts.values().map(|c| c.info.clone()).collect()
    }

    pub fn get_current_context(&self) -> &str {
        &self.current_context
    }

    pub fn set_context(&mut self, name: &str) -> anyhow::Result<()> {
        if !self.contexts.contains_key(name) {
            anyhow::bail!("Mock context \"{name}\" not found.");
        }
        self.current_context = name.to_string();
        Ok(())
    }

    pub fn get_context_namespace(&self, name: &str) -> Option<String> {
        self.contexts
            .get(name)
            .and_then(|c| c.default_namespace.clone())
    }

    fn current_ctx(&self) -> anyhow::Result<&MockContext> {
        self.contexts
            .get(&self.current_context)
            .ok_or_else(|| anyhow::anyhow!("No active mock context."))
    }

    fn current_ctx_mut(&mut self) -> anyhow::Result<&mut MockContext> {
        self.contexts
            .get_mut(&self.current_context)
            .ok_or_else(|| anyhow::anyhow!("No active mock context."))
    }

    pub fn list_namespaces(&self) -> anyhow::Result<Vec<String>> {
        Ok(self.current_ctx()?.namespaces.keys().cloned().collect())
    }

    pub fn list_secrets(
        &self,
        namespace: &str,
        is_hidden: impl Fn(&str) -> bool,
    ) -> anyhow::Result<Vec<SecretRef>> {
        let ns = self
            .current_ctx()?
            .namespaces
            .get(namespace)
            .ok_or_else(|| anyhow::anyhow!("Mock namespace \"{namespace}\" not found."))?;
        let mut refs: Vec<SecretRef> = ns
            .secrets
            .iter()
            .filter(|(name, sec)| sec.secret_type == "Opaque" && !is_hidden(name))
            .map(|(name, sec)| SecretRef {
                name: name.clone(),
                secret_type: sec.secret_type.clone(),
            })
            .collect();
        refs.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(refs)
    }

    pub fn read_secret(&self, namespace: &str, name: &str) -> anyhow::Result<LoadedSecret> {
        let ns = self
            .current_ctx()?
            .namespaces
            .get(namespace)
            .ok_or_else(|| anyhow::anyhow!("Mock namespace \"{namespace}\" not found."))?;
        let sec = ns
            .secrets
            .get(name)
            .ok_or_else(|| anyhow::anyhow!("Mock secret \"{name}\" not found."))?;
        Ok(LoadedSecret {
            name: name.to_string(),
            namespace: namespace.to_string(),
            secret_type: sec.secret_type.clone(),
            resource_version: Some(sec.resource_version.to_string()),
            entries: entries_from_bytes(&sec.data),
        })
    }

    pub fn read_secret_backups(
        &self,
        namespace: &str,
        secret_name: &str,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        let backup_name = format!("{secret_name}-backup");
        let ns = self
            .current_ctx()?
            .namespaces
            .get(namespace)
            .ok_or_else(|| anyhow::anyhow!("Mock namespace \"{namespace}\" not found."))?;
        let Some(sec) = ns.secrets.get(&backup_name) else {
            return Ok(None);
        };
        let bytes = sec.data.get("BACKUP").cloned().ok_or_else(|| {
            anyhow::anyhow!("Secret \"{backup_name}\" does not contain a \"BACKUP\" key.")
        })?;
        Ok(Some(bytes))
    }

    pub fn patch_secret(
        &mut self,
        namespace: &str,
        name: &str,
        body: &MergePatchBody,
    ) -> anyhow::Result<Option<String>> {
        let ns = self
            .current_ctx_mut()?
            .namespaces
            .get_mut(namespace)
            .ok_or_else(|| anyhow::anyhow!("Mock namespace \"{namespace}\" not found."))?;
        let sec = ns
            .secrets
            .get_mut(name)
            .ok_or_else(|| anyhow::anyhow!("Mock secret \"{name}\" not found."))?;

        if let Some(deletes) = &body.data {
            for (k, v) in deletes {
                if v.is_none() {
                    sec.data.remove(k);
                }
            }
        }
        if let Some(upserts) = &body.string_data {
            for (k, v) in upserts {
                sec.data.insert(k.clone(), v.as_bytes().to_vec());
            }
        }
        sec.resource_version += 1;
        let new_rv = sec.resource_version.to_string();
        let snapshot_data: BTreeMap<String, String> = sec
            .data
            .iter()
            .map(|(k, v)| (k.clone(), STANDARD.encode(v)))
            .collect();

        // Simulate the secret controller appending a new backup snapshot automatically.
        let backup_name = format!("{name}-backup");
        let mut list: Vec<serde_json::Value> = ns
            .secrets
            .get(&backup_name)
            .and_then(|b| b.data.get("BACKUP"))
            .and_then(|bytes| serde_json::from_slice(bytes).ok())
            .unwrap_or_default();
        list.push(json!({
            "backupTime": Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            "data": snapshot_data,
        }));
        let entry = ns.secrets.entry(backup_name).or_insert_with(|| MockSecret {
            secret_type: "Opaque".to_string(),
            resource_version: 1,
            data: BTreeMap::new(),
        });
        entry.resource_version += 1;
        entry
            .data
            .insert("BACKUP".to_string(), serde_json::to_vec(&list)?);

        Ok(Some(new_rv))
    }

    pub fn find_deployments_using_secret(
        &self,
        namespace: &str,
        secret_name: &str,
    ) -> anyhow::Result<Vec<String>> {
        let ns = self
            .current_ctx()?
            .namespaces
            .get(namespace)
            .ok_or_else(|| anyhow::anyhow!("Mock namespace \"{namespace}\" not found."))?;
        Ok(ns
            .deployments_by_secret
            .get(secret_name)
            .cloned()
            .unwrap_or_default())
    }

    pub async fn restart_deployments_using_secret<F>(
        &self,
        namespace: &str,
        secret_name: &str,
        mut on_progress: F,
    ) -> anyhow::Result<Vec<String>>
    where
        F: FnMut(&str, RestartStatus),
    {
        let targets = self.find_deployments_using_secret(namespace, secret_name)?;
        for name in &targets {
            on_progress(name, RestartStatus::Running);
            tokio::time::sleep(Duration::from_millis(150)).await;
            on_progress(name, RestartStatus::Done);
        }
        Ok(targets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::k8s::backups::parse_backup_json;

    #[test]
    fn mock_client_loads_contexts_secrets_and_backups() {
        let mock = MockK8sClient::new();
        assert_eq!(mock.get_current_context(), "mock-staging");
        assert_eq!(mock.list_contexts().len(), 2);

        let secrets = mock
            .list_secrets("storefront", |n| n.ends_with("-backup"))
            .unwrap();
        assert!(secrets.iter().any(|s| s.name == "storefront"));
        assert!(secrets.iter().all(|s| !s.name.ends_with("-backup")));

        let loaded = mock.read_secret("storefront", "storefront").unwrap();
        assert!(loaded.entries.iter().any(|e| e.key == "FEATURE_FLAGS"));
        assert!(
            loaded
                .entries
                .iter()
                .any(|e| e.key == "TLS_RAW_KEY" && e.binary)
        );

        let backup_bytes = mock
            .read_secret_backups("storefront", "storefront")
            .unwrap()
            .expect("should have backup secret");
        let snaps = parse_backup_json(&backup_bytes).unwrap();
        assert_eq!(snaps.len(), 5);

        // Secret without backup returns Ok(None)
        assert!(
            mock.read_secret_backups("storefront", "no-backup-secret")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn mock_patch_updates_secret_and_appends_backup() {
        let mut mock = MockK8sClient::new();
        let mut upserts = BTreeMap::new();
        upserts.insert("LOG_LEVEL".to_string(), "error".to_string());
        let patch = MergePatchBody {
            metadata: None,
            string_data: Some(upserts),
            data: None,
        };
        mock.patch_secret("storefront", "storefront", &patch)
            .unwrap();

        let loaded = mock.read_secret("storefront", "storefront").unwrap();
        assert_eq!(
            loaded
                .entries
                .iter()
                .find(|e| e.key == "LOG_LEVEL")
                .unwrap()
                .value,
            "error"
        );

        let backup_bytes = mock
            .read_secret_backups("storefront", "storefront")
            .unwrap()
            .unwrap();
        let snaps = parse_backup_json(&backup_bytes).unwrap();
        assert_eq!(snaps.len(), 6);
        assert_eq!(
            snaps[0]
                .entries
                .iter()
                .find(|e| e.key == "LOG_LEVEL")
                .unwrap()
                .value,
            "error"
        );
    }
}
