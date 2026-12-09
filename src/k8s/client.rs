use std::collections::BTreeMap;

use chrono::{SecondsFormat, Utc};
use k8s_openapi::api::apps::v1::Deployment;
use k8s_openapi::api::core::v1::{Namespace, Secret};
use kube::api::{ListParams, Patch, PatchParams};
use kube::config::{KubeConfigOptions, Kubeconfig};
use kube::{Api, Client, Config};
use serde_json::json;

use crate::state::config::{AppConfig, is_secret_hidden, load_config};
use crate::state::store::RestartStatus;

use super::secrets::entries_from_bytes;
use super::types::{ContextInfo, LoadedSecret, MergePatchBody, SecretRef};

/// Thin wrapper around `kube::Client` that loads the default kubeconfig
/// (same one kubectl uses) and exposes just the operations the TUI needs.
pub struct K8sClient {
    kubeconfig: Kubeconfig,
    current_context: String,
    client: Client,
    config: AppConfig,
}

impl K8sClient {
    /// Load the default kubeconfig and initialize a `kube::Client` for its current context.
    pub async fn new() -> anyhow::Result<Self> {
        let kubeconfig = Kubeconfig::read()?;
        let current_context = kubeconfig.current_context.clone().unwrap_or_default();
        let client_config =
            Config::from_custom_kubeconfig(kubeconfig.clone(), &KubeConfigOptions::default())
                .await?;
        let client = Client::try_from(client_config)?;
        let config = load_config();
        Ok(Self {
            kubeconfig,
            current_context,
            client,
            config,
        })
    }

    /// All contexts defined in the kubeconfig.
    pub fn list_contexts(&self) -> Vec<ContextInfo> {
        self.kubeconfig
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
            .collect()
    }

    /// The currently selected context name (may be empty if none set).
    pub fn get_current_context(&self) -> &str {
        &self.current_context
    }

    /// Switch context and rebuild the API client so the new credentials/server take effect.
    pub async fn set_context(&mut self, name: &str) -> anyhow::Result<()> {
        let options = KubeConfigOptions {
            context: Some(name.to_string()),
            ..Default::default()
        };
        let client_config =
            Config::from_custom_kubeconfig(self.kubeconfig.clone(), &options).await?;
        self.client = Client::try_from(client_config)?;
        self.current_context = name.to_string();
        Ok(())
    }

    /// The default namespace declared on a context, if any.
    pub fn get_context_namespace(&self, name: &str) -> Option<String> {
        self.kubeconfig
            .contexts
            .iter()
            .find(|c| c.name == name)
            .and_then(|c| c.context.as_ref())
            .and_then(|ctx| ctx.namespace.clone())
    }

    /// List namespace names, sorted.
    pub async fn list_namespaces(&self) -> anyhow::Result<Vec<String>> {
        let api: Api<Namespace> = Api::all(self.client.clone());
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
        let api: Api<Secret> = Api::namespaced(self.client.clone(), namespace);
        let list = api.list(&ListParams::default()).await?;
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
        let api: Api<Secret> = Api::namespaced(self.client.clone(), namespace);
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

    /// Apply a JSON merge patch to a secret, touching only the keys in `body`.
    /// Returns the new resourceVersion when the server reports one.
    pub async fn patch_secret(
        &self,
        namespace: &str,
        name: &str,
        body: &MergePatchBody,
    ) -> anyhow::Result<Option<String>> {
        let api: Api<Secret> = Api::namespaced(self.client.clone(), namespace);
        let updated = api
            .patch(name, &PatchParams::default(), &Patch::Merge(body))
            .await?;
        Ok(updated.metadata.resource_version)
    }

    /// List deployments in a namespace.
    pub async fn list_deployments(&self, namespace: &str) -> anyhow::Result<Vec<Deployment>> {
        let api: Api<Deployment> = Api::namespaced(self.client.clone(), namespace);
        let list = api.list(&ListParams::default()).await?;
        Ok(list.items)
    }

    /// Names of deployments in the namespace that reference `secret_name`.
    pub async fn find_deployments_using_secret(
        &self,
        namespace: &str,
        secret_name: &str,
    ) -> anyhow::Result<Vec<String>> {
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
        let deployments = self.list_deployments(namespace).await?;
        let targets: Vec<Deployment> = deployments
            .into_iter()
            .filter(|d| deployment_uses_secret(d, secret_name))
            .collect();
        let restarted_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        let api: Api<Deployment> = Api::namespaced(self.client.clone(), namespace);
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
        if v.secret
            .as_ref()
            .and_then(|s| s.secret_name.as_deref())
            == Some(secret)
        {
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

/// Whether an error is an authentication failure (expired gcloud token, 401, etc.).
pub fn is_auth_error(err: &anyhow::Error) -> bool {
    if let Some(kube::Error::Api(status)) = err.downcast_ref::<kube::Error>()
        && status.code == 401
    {
        return true;
    }
    let msg = err.to_string().to_lowercase();
    msg.contains("unauthorized") || msg.contains("exec plugin") || msg.contains("gcloud")
}

/// Extract a human-friendly message from a kube/client error.
pub fn describe_error(err: &anyhow::Error) -> String {
    if let Some(kube::Error::Api(status)) = err.downcast_ref::<kube::Error>() {
        return status.message.clone();
    }
    err.to_string()
}
