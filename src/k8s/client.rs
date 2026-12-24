use std::collections::BTreeMap;

use chrono::{SecondsFormat, Utc};
use k8s_openapi::api::apps::v1::Deployment;
use k8s_openapi::api::core::v1::{Namespace, Secret};
use kube::api::{ListParams, Patch, PatchParams};
use kube::config::{ExecInteractiveMode, KubeConfigOptions, Kubeconfig};
use kube::{Api, Client, Config};
use serde_json::json;

use crate::state::config::{AppConfig, is_secret_hidden, load_config};
use crate::state::store::RestartStatus;

use super::mock::MockK8sClient;
use super::secrets::entries_from_bytes;
use super::types::{ContextInfo, LoadedSecret, MergePatchBody, SecretRef};

enum Backend {
    Live {
        kubeconfig: Box<Kubeconfig>,
        current_context: String,
        client: Option<Client>,
    },
    Mock(MockK8sClient),
}

/// Thin wrapper around `kube::Client` (or an in-memory mock backend) that loads
/// the default kubeconfig and exposes just the operations the TUI needs.
pub struct K8sClient {
    backend: Backend,
    config: AppConfig,
}

impl K8sClient {
    /// Load the default kubeconfig without eagerly connecting or running auth
    /// exec plugins. Call [`set_context`](Self::set_context) to build the
    /// underlying `kube::Client` for a specific context.
    pub fn new() -> anyhow::Result<Self> {
        let kubeconfig = Kubeconfig::read()?;
        let config = load_config();
        Ok(Self::from_kubeconfig(kubeconfig, config))
    }

    /// Construct a `K8sClient` backed by in-memory mock data (no cluster needed).
    pub fn new_mock() -> Self {
        Self {
            backend: Backend::Mock(MockK8sClient::new()),
            config: load_config(),
        }
    }

    /// Construct a `K8sClient` from an already-loaded `Kubeconfig` and `AppConfig`.
    pub fn from_kubeconfig(kubeconfig: Kubeconfig, config: AppConfig) -> Self {
        let current_context = kubeconfig.current_context.clone().unwrap_or_default();
        Self {
            backend: Backend::Live {
                kubeconfig: Box::new(kubeconfig),
                current_context,
                client: None,
            },
            config,
        }
    }

    fn require_live_client(&self) -> anyhow::Result<Client> {
        match &self.backend {
            Backend::Live { client, .. } => client
                .clone()
                .ok_or_else(|| anyhow::anyhow!("No active Kubernetes context selected.")),
            Backend::Mock(_) => unreachable!("require_live_client called on mock backend"),
        }
    }

    /// All contexts defined in the kubeconfig.
    pub fn list_contexts(&self) -> Vec<ContextInfo> {
        match &self.backend {
            Backend::Live { kubeconfig, .. } => kubeconfig
                .contexts
                .iter()
                .map(|c| {
                    let ctx = c.context.as_ref();
                    ContextInfo {
                        name: c.name.clone(),
                        cluster: ctx.map(|x| x.cluster.clone()).unwrap_or_default(),
                        user: ctx.and_then(|x| x.user.clone()).unwrap_or_default(),
                    }
                })
                .collect(),
            Backend::Mock(m) => m.list_contexts(),
        }
    }

    /// The currently selected context name (may be empty if none set).
    pub fn get_current_context(&self) -> &str {
        match &self.backend {
            Backend::Live {
                current_context, ..
            } => current_context,
            Backend::Mock(m) => m.get_current_context(),
        }
    }

    /// Whether the underlying client is initialized for the current context.
    pub fn is_connected(&self) -> bool {
        match &self.backend {
            Backend::Live { client, .. } => client.is_some(),
            Backend::Mock(_) => true,
        }
    }

    /// Switch context and rebuild the API client transactionally so a failed
    /// switch never leaves `current_context` or `client` in a half-mutated state.
    pub async fn set_context(&mut self, name: &str) -> anyhow::Result<()> {
        match &mut self.backend {
            Backend::Live {
                kubeconfig,
                current_context,
                client,
            } => {
                let options = KubeConfigOptions {
                    context: Some(name.to_string()),
                    ..Default::default()
                };
                let mut client_config = Config::from_custom_kubeconfig(
                    non_interactive_kubeconfig(kubeconfig),
                    &options,
                )
                .await?;
                client_config.read_timeout = Some(std::time::Duration::from_secs(30));
                let new_client = Client::try_from(client_config)?;
                *current_context = name.to_string();
                *client = Some(new_client);
                Ok(())
            }
            Backend::Mock(m) => m.set_context(name),
        }
    }

    /// Re-read kubeconfig from disk and rebuild the active context's client (used on auth retry).
    pub async fn reload_current_context(&mut self) -> anyhow::Result<()> {
        let ctx_name = match &mut self.backend {
            Backend::Live {
                kubeconfig,
                current_context,
                ..
            } => {
                if let Ok(fresh) = Kubeconfig::read() {
                    **kubeconfig = fresh;
                }
                current_context.clone()
            }
            Backend::Mock(_) => return Ok(()),
        };
        if !ctx_name.is_empty() {
            self.set_context(&ctx_name).await?;
        }
        Ok(())
    }

    /// Whether the active context's kubeconfig uses a `gcloud` / `gke-gcloud-auth-plugin` exec plugin.
    pub fn uses_gcloud_auth(&self) -> bool {
        match &self.backend {
            Backend::Live {
                kubeconfig,
                current_context,
                ..
            } => {
                let Some(user_name) = kubeconfig
                    .contexts
                    .iter()
                    .find(|c| c.name == *current_context)
                    .and_then(|c| c.context.as_ref())
                    .and_then(|ctx| ctx.user.as_deref())
                else {
                    return false;
                };
                kubeconfig
                    .auth_infos
                    .iter()
                    .find(|a| a.name == user_name)
                    .and_then(|a| a.auth_info.as_ref())
                    .and_then(|info| info.exec.as_ref())
                    .and_then(|exec| exec.command.as_deref())
                    .is_some_and(|cmd| {
                        let lower = cmd.to_lowercase();
                        lower.contains("gcloud")
                    })
            }
            Backend::Mock(_) => false,
        }
    }

    /// The default namespace declared on a context, if any.
    pub fn get_context_namespace(&self, name: &str) -> Option<String> {
        match &self.backend {
            Backend::Live { kubeconfig, .. } => kubeconfig
                .contexts
                .iter()
                .find(|c| c.name == name)
                .and_then(|c| c.context.as_ref())
                .and_then(|ctx| ctx.namespace.clone()),
            Backend::Mock(m) => m.get_context_namespace(name),
        }
    }

    /// List namespace names, sorted.
    pub async fn list_namespaces(&self) -> anyhow::Result<Vec<String>> {
        if let Backend::Mock(m) = &self.backend {
            return m.list_namespaces();
        }
        let api: Api<Namespace> = Api::all(self.require_live_client()?);
        let list = api.list(&ListParams::default()).await?;
        let mut names: Vec<String> = list
            .items
            .into_iter()
            .filter_map(|n| n.metadata.name)
            .collect();
        names.sort();
        Ok(names)
    }

    /// List Opaque secrets in a namespace (minus configured exclusions), sorted by name.
    pub async fn list_secrets(&self, namespace: &str) -> anyhow::Result<Vec<SecretRef>> {
        if let Backend::Mock(m) = &self.backend {
            return m.list_secrets(namespace, |name| is_secret_hidden(name, &self.config));
        }
        let api: Api<Secret> = Api::namespaced(self.require_live_client()?, namespace);
        let list = api
            .list(&ListParams::default().fields("type=Opaque"))
            .await?;
        let mut refs: Vec<SecretRef> = list
            .items
            .into_iter()
            .filter_map(|s| {
                let name = s.metadata.name.unwrap_or_default();
                let secret_type = s.type_.unwrap_or_else(|| "Opaque".to_string());
                if name.is_empty()
                    || secret_type != "Opaque"
                    || is_secret_hidden(&name, &self.config)
                {
                    return None;
                }
                Some(SecretRef { name, secret_type })
            })
            .collect();
        refs.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(refs)
    }

    /// Read a secret and map it into editable entries.
    pub async fn read_secret(&self, namespace: &str, name: &str) -> anyhow::Result<LoadedSecret> {
        if let Backend::Mock(m) = &self.backend {
            return m.read_secret(namespace, name);
        }
        let api: Api<Secret> = Api::namespaced(self.require_live_client()?, namespace);
        let secret = api.get(name).await?;
        let raw_data: BTreeMap<String, Vec<u8>> = secret
            .data
            .unwrap_or_default()
            .into_iter()
            .map(|(k, v)| (k, v.0))
            .collect();
        Ok(LoadedSecret {
            name: name.to_string(),
            namespace: namespace.to_string(),
            secret_type: secret.type_.unwrap_or_else(|| "Opaque".to_string()),
            resource_version: secret.metadata.resource_version,
            entries: entries_from_bytes(&raw_data),
        })
    }

    /// Read the companion `<secret_name>-backup` Secret and return the raw
    /// bytes of its `BACKUP` data key. Returns `Ok(None)` if the backup Secret
    /// does not exist (HTTP 404).
    pub async fn read_secret_backups(
        &self,
        namespace: &str,
        secret_name: &str,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        if let Backend::Mock(m) = &self.backend {
            return m.read_secret_backups(namespace, secret_name);
        }
        let backup_name = format!("{secret_name}-backup");
        if backup_name.len() > 253 {
            return Ok(None);
        }
        let api: Api<Secret> = Api::namespaced(self.require_live_client()?, namespace);
        let secret = match api.get(&backup_name).await {
            Ok(s) => s,
            Err(kube::Error::Api(status)) if status.code == 404 => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let bytes = secret
            .data
            .and_then(|mut d| d.remove("BACKUP"))
            .map(|b| b.0)
            .ok_or_else(|| {
                anyhow::anyhow!("Secret \"{backup_name}\" does not contain a \"BACKUP\" key.")
            })?;
        Ok(Some(bytes))
    }

    /// Apply a JSON merge patch to a secret, touching only the keys in `body`.
    /// Returns the new resourceVersion when the server reports one.
    pub async fn patch_secret(
        &mut self,
        namespace: &str,
        name: &str,
        body: &MergePatchBody,
    ) -> anyhow::Result<Option<String>> {
        if let Backend::Mock(m) = &mut self.backend {
            return m.patch_secret(namespace, name, body);
        }
        let api: Api<Secret> = Api::namespaced(self.require_live_client()?, namespace);
        let updated = api
            .patch(name, &PatchParams::default(), &Patch::Merge(body))
            .await?;
        Ok(updated.metadata.resource_version)
    }

    /// List deployments in a namespace.
    pub async fn list_deployments(&self, namespace: &str) -> anyhow::Result<Vec<Deployment>> {
        if let Backend::Mock(_) = &self.backend {
            return Ok(Vec::new());
        }
        let api: Api<Deployment> = Api::namespaced(self.require_live_client()?, namespace);
        let list = api.list(&ListParams::default()).await?;
        Ok(list.items)
    }

    /// Names of deployments in the namespace that reference `secret_name`.
    pub async fn find_deployments_using_secret(
        &self,
        namespace: &str,
        secret_name: &str,
    ) -> anyhow::Result<Vec<String>> {
        if let Backend::Mock(m) = &self.backend {
            return m.find_deployments_using_secret(namespace, secret_name);
        }
        let deployments = self.list_deployments(namespace).await?;
        Ok(deployments
            .into_iter()
            .filter(|d| deployment_uses_secret(d, secret_name))
            .filter_map(|d| d.metadata.name)
            .collect())
    }

    /// Rolling-restart every deployment in the namespace that references `secret_name`
    /// (via envFrom, env secretKeyRef, mounted/projected secret volumes, or image pull secrets).
    /// Returns the restarted deployment names.
    pub async fn restart_deployments_using_secret<F>(
        &self,
        namespace: &str,
        secret_name: &str,
        mut on_progress: F,
    ) -> anyhow::Result<Vec<String>>
    where
        F: FnMut(&str, RestartStatus),
    {
        if let Backend::Mock(m) = &self.backend {
            return m
                .restart_deployments_using_secret(namespace, secret_name, on_progress)
                .await;
        }
        let deployments = self.list_deployments(namespace).await?;
        let targets: Vec<Deployment> = deployments
            .into_iter()
            .filter(|d| deployment_uses_secret(d, secret_name))
            .collect();
        let restarted_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        let api: Api<Deployment> = Api::namespaced(self.require_live_client()?, namespace);
        let mut names = Vec::new();

        for dep in targets {
            let Some(name) = dep.metadata.name else {
                continue;
            };
            on_progress(&name, RestartStatus::Running);
            let patch = json!({
                "spec": {
                    "template": {
                        "metadata": {
                            "annotations": {
                                "kubectl.kubernetes.io/restartedAt": restarted_at
                            }
                        }
                    }
                }
            });
            match api
                .patch(&name, &PatchParams::default(), &Patch::Strategic(&patch))
                .await
            {
                Ok(_) => {
                    on_progress(&name, RestartStatus::Done);
                    names.push(name);
                }
                Err(_) => {
                    on_progress(&name, RestartStatus::Error);
                }
            }
        }

        Ok(names)
    }
}

/// Whether a deployment's pod template references the named secret.
pub fn deployment_uses_secret(dep: &Deployment, secret: &str) -> bool {
    let Some(spec) = dep.spec.template.spec.as_ref() else {
        return false;
    };

    let containers = spec
        .containers
        .iter()
        .chain(spec.init_containers.iter().flatten());
    for c in containers {
        for ef in c.env_from.iter().flatten() {
            if ef.secret_ref.as_ref().map(|r| r.name.as_str()) == Some(secret) {
                return true;
            }
        }
        for e in c.env.iter().flatten() {
            if e.value_from
                .as_ref()
                .and_then(|vf| vf.secret_key_ref.as_ref())
                .map(|r| r.name.as_str())
                == Some(secret)
            {
                return true;
            }
        }
    }

    for v in spec.volumes.iter().flatten() {
        if v.secret.as_ref().and_then(|s| s.secret_name.as_deref()) == Some(secret) {
            return true;
        }
        if let Some(projected) = &v.projected {
            for src in projected.sources.iter().flatten() {
                if src.secret.as_ref().map(|s| s.name.as_str()) == Some(secret) {
                    return true;
                }
            }
        }
    }

    for ips in spec.image_pull_secrets.iter().flatten() {
        if ips.name == secret {
            return true;
        }
    }

    false
}

/// Whether an error is an authentication failure (HTTP 401 or kube auth/exec plugin error).
pub fn is_auth_error(err: &anyhow::Error) -> bool {
    if let Some(kube_err) = err.downcast_ref::<kube::Error>() {
        return match kube_err {
            kube::Error::Api(status) => status.code == 401,
            kube::Error::Auth(_) => true,
            _ => false,
        };
    }
    let msg = format!("{err:#}").to_lowercase();
    msg.contains("exec plugin") || msg.contains("gke-gcloud-auth-plugin")
}

/// Redact `user:password@` credentials from any URL embedded in an error string.
fn redact_url_credentials(s: &str) -> String {
    crate::util::mask::mask_connection_string(s).unwrap_or_else(|| s.to_string())
}

/// Extract a human-friendly, sanitized message from a kube/client error.
/// Redacts proxy credentials and suppresses raw exec-plugin stdout/stderr.
pub fn describe_error(err: &anyhow::Error) -> String {
    if let Some(kube_err) = err.downcast_ref::<kube::Error>() {
        match kube_err {
            kube::Error::Api(status) if status.code == 409 => {
                return "Conflict (409): secret was modified in the cluster since it was loaded — press Alt+r / ⌥r to reload."
                    .to_string();
            }
            kube::Error::Api(status) => {
                return crate::util::text::sanitize_single_line(&redact_url_credentials(
                    &status.message,
                ));
            }
            kube::Error::Auth(_) => {
                return "Authentication failed (token expired or exec credential plugin error)."
                    .to_string();
            }
            _ => {}
        }
    }
    crate::util::text::sanitize_single_line(&redact_url_credentials(&format!("{err:#}")))
}

/// Return a copy of `kubeconfig` with every exec auth plugin forced to
/// `interactiveMode: Never` so `kube-client` pipes stderr/stdin instead of
/// inheriting the terminal and corrupting the TUI alternate screen.
fn non_interactive_kubeconfig(kubeconfig: &Kubeconfig) -> Kubeconfig {
    let mut cloned = kubeconfig.clone();
    for named_auth in &mut cloned.auth_infos {
        if let Some(auth_info) = named_auth.auth_info.as_mut()
            && let Some(exec) = auth_info.exec.as_mut()
        {
            exec.interactive_mode = Some(ExecInteractiveMode::Never);
        }
    }
    cloned
}

#[cfg(test)]
mod tests {
    use super::*;
    use kube::config::{Cluster, Context, NamedCluster, NamedContext};

    fn sample_kubeconfig(current: Option<&str>) -> Kubeconfig {
        Kubeconfig {
            clusters: vec![NamedCluster {
                name: "dev-cluster".to_string(),
                cluster: Some(Cluster {
                    server: Some("https://127.0.0.1:6443".to_string()),
                    insecure_skip_tls_verify: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            contexts: vec![NamedContext {
                name: "dev".to_string(),
                context: Some(Context {
                    cluster: "dev-cluster".to_string(),
                    namespace: Some("staging".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            current_context: current.map(str::to_string),
            ..Default::default()
        }
    }

    fn empty_config() -> AppConfig {
        AppConfig::default()
    }

    #[test]
    fn from_kubeconfig_succeeds_without_current_context() {
        let client = K8sClient::from_kubeconfig(sample_kubeconfig(None), empty_config());
        assert_eq!(client.get_current_context(), "");
        assert!(!client.is_connected());
        let ctxs = client.list_contexts();
        assert_eq!(ctxs.len(), 1);
        assert_eq!(ctxs[0].name, "dev");
        assert_eq!(
            client.get_context_namespace("dev").as_deref(),
            Some("staging")
        );
    }

    #[tokio::test]
    async fn set_context_builds_https_client() {
        let mut client = K8sClient::from_kubeconfig(sample_kubeconfig(Some("dev")), empty_config());
        client
            .set_context("dev")
            .await
            .expect("should build kube::Client with rustls-tls");
        assert!(client.is_connected());
        assert_eq!(client.get_current_context(), "dev");
    }

    #[test]
    fn non_interactive_kubeconfig_forces_exec_never() {
        use kube::config::{AuthInfo, ExecConfig, NamedAuthInfo};

        let mut kc = sample_kubeconfig(Some("dev"));
        kc.auth_infos = vec![
            NamedAuthInfo {
                name: "gke-if-available".to_string(),
                auth_info: Some(AuthInfo {
                    exec: Some(ExecConfig {
                        command: Some("gke-gcloud-auth-plugin".to_string()),
                        interactive_mode: Some(ExecInteractiveMode::IfAvailable),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            NamedAuthInfo {
                name: "gke-always".to_string(),
                auth_info: Some(AuthInfo {
                    exec: Some(ExecConfig {
                        command: Some("gke-gcloud-auth-plugin".to_string()),
                        interactive_mode: Some(ExecInteractiveMode::Always),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            NamedAuthInfo {
                name: "gke-none".to_string(),
                auth_info: Some(AuthInfo {
                    exec: Some(ExecConfig {
                        command: Some("gke-gcloud-auth-plugin".to_string()),
                        interactive_mode: None,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            NamedAuthInfo {
                name: "static-token".to_string(),
                auth_info: Some(AuthInfo::default()),
                ..Default::default()
            },
        ];

        let sanitized = non_interactive_kubeconfig(&kc);
        for name in ["gke-if-available", "gke-always", "gke-none"] {
            let mode = sanitized
                .auth_infos
                .iter()
                .find(|a| a.name == name)
                .and_then(|a| a.auth_info.as_ref())
                .and_then(|i| i.exec.as_ref())
                .and_then(|e| e.interactive_mode.clone());
            assert_eq!(
                mode,
                Some(ExecInteractiveMode::Never),
                "expected interactiveMode=Never for {name}"
            );
        }
        let static_exec = sanitized
            .auth_infos
            .iter()
            .find(|a| a.name == "static-token")
            .and_then(|a| a.auth_info.as_ref())
            .and_then(|i| i.exec.as_ref());
        assert!(static_exec.is_none());
    }

    #[test]
    fn auth_error_detection_and_sanitization() {
        let exec_err = anyhow::anyhow!(
            "exec plugin gke-gcloud-auth-plugin failed:\nERROR: (gcloud.auth.print-access-token) You do not currently have an active account selected."
        );
        assert!(is_auth_error(&exec_err));
        let described = describe_error(&exec_err);
        assert!(!described.contains('\n'));
    }
}
