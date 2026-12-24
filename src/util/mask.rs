use serde_json::Value;

/// How secret values are displayed in the main secret table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaskMode {
    /// Default: mask only sensitive keys (tokens, api_key, secrets), sensitive
    /// JSON fields (e.g. `secret` in ESCHER_KEY_POOL), and passwords in URLs.
    #[default]
    Smart,
    /// Show all values in plaintext.
    Reveal,
    /// Mask every non-empty value.
    HideAll,
}

impl MaskMode {
    /// Rotate through `Smart -> Reveal -> HideAll -> Smart`.
    pub fn next(self) -> Self {
        match self {
            MaskMode::Smart => MaskMode::Reveal,
            MaskMode::Reveal => MaskMode::HideAll,
            MaskMode::HideAll => MaskMode::Smart,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MaskMode::Smart => "smart",
            MaskMode::Reveal => "reveal",
            MaskMode::HideAll => "hide all",
        }
    }
}

const MASK_STR: &str = "••••••••";
const SHORT_MASK: &str = "••••";

fn normalize_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_sensitive_name(name: &str) -> bool {
    let norm = normalize_name(name);
    if norm.is_empty() {
        return false;
    }
    const PATTERNS: &[&str] = &[
        "secret",
        "token",
        "apikey",
        "password",
        "passwd",
        "dbpass",
        "pwd",
        "privatekey",
        "tlskey",
        "sshkey",
        "rsakey",
        "masterkey",
        "clientkey",
        "accesskey",
        "signingkey",
        "encryptionkey",
        "authkey",
        "credential",
        "passphrase",
        "bearer",
        "jwt",
        "hmac",
        "stripekey",
        "stripelivekey",
        "stripetestkey",
    ];
    PATTERNS.iter().any(|p| norm.contains(p))
}

/// Detect common high-confidence secret value formats (PEM private keys, cloud/SaaS tokens)
/// even when stored under a generic key name.
fn value_looks_like_secret(val: &str) -> bool {
    let trimmed = val.trim();
    if trimmed.contains("-----BEGIN ") && trimmed.contains("PRIVATE KEY-----") {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "AKIA",
        "ASIA",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "xapp-",
        "sk_live_",
        "rk_live_",
        "sk_test_",
        "rk_test_",
        "whsec_",
        "AIza",
        "Bearer ",
        "Basic ",
    ];
    PREFIXES.iter().any(|p| trimmed.starts_with(p))
}

/// Mask the password or single-token authstring portion of URL/connection strings like
/// `postgres://user:password@host:5432/db`, `redis://:secret@host`, or
/// `https://auth-token@example.com/api`.
/// Returns `Some(masked)` if at least one connection-string credential was masked.
pub fn mask_connection_string(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut changed = false;

    while let Some(scheme_pos) = rest.find("://") {
        let after_scheme_idx = scheme_pos + 3;
        out.push_str(&rest[..after_scheme_idx]);
        let after_scheme = &rest[after_scheme_idx..];

        // Authority runs until '/', '?', '#', or whitespace/quote.
        let auth_end = after_scheme
            .find(['/', '?', '#', ' ', '\t', '\n', '\r', '"', '\''])
            .unwrap_or(after_scheme.len());
        let authority = &after_scheme[..auth_end];

        if let Some(at_pos) = authority.rfind('@') {
            let userinfo = &authority[..at_pos];
            let hostport = &authority[at_pos..]; // includes '@'
            if let Some(colon_pos) = userinfo.find(':') {
                let user = &userinfo[..colon_pos];
                let pass = &userinfo[colon_pos + 1..];
                if !pass.is_empty() {
                    out.push_str(user);
                    out.push(':');
                    out.push_str(SHORT_MASK);
                    out.push_str(hostport);
                    changed = true;
                } else {
                    out.push_str(authority);
                }
            } else if !userinfo.is_empty() {
                out.push_str(SHORT_MASK);
                out.push_str(hostport);
                changed = true;
            } else {
                out.push_str(authority);
            }
        } else {
            out.push_str(authority);
        }

        rest = &after_scheme[auth_end..];
    }

    if changed {
        out.push_str(rest);
        Some(out)
    } else {
        None
    }
}

fn mask_json_value(val: &mut Value, parent_sensitive: bool) {
    match val {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                let key_sensitive = is_sensitive_name(k);
                let effective = parent_sensitive || key_sensitive;
                match v {
                    Value::String(s) => {
                        if (effective || value_looks_like_secret(s)) && !s.is_empty() {
                            *s = SHORT_MASK.to_string();
                        } else if let Some(masked) = mask_connection_string(s) {
                            *s = masked;
                        }
                    }
                    Value::Number(_) | Value::Bool(_) if effective => {
                        *v = Value::String(SHORT_MASK.to_string());
                    }
                    _ => mask_json_value(v, effective),
                }
            }
        }
        Value::Array(arr) => {
            for item in arr.iter_mut() {
                match item {
                    Value::String(s) => {
                        if (parent_sensitive || value_looks_like_secret(s)) && !s.is_empty() {
                            *s = SHORT_MASK.to_string();
                        } else if let Some(masked) = mask_connection_string(s) {
                            *s = masked;
                        }
                    }
                    Value::Number(_) | Value::Bool(_) if parent_sensitive => {
                        *item = Value::String(SHORT_MASK.to_string());
                    }
                    _ => mask_json_value(item, parent_sensitive),
                }
            }
        }
        Value::String(s) => {
            if (parent_sensitive || value_looks_like_secret(s)) && !s.is_empty() {
                *s = SHORT_MASK.to_string();
            } else if let Some(masked) = mask_connection_string(s) {
                *s = masked;
            }
        }
        Value::Number(_) | Value::Bool(_) if parent_sensitive => {
            *val = Value::String(SHORT_MASK.to_string());
        }
        _ => {}
    }
}

/// Produce the display string for a secret value under `mode`.
pub fn mask_value_for_display(key: &str, value: &str, mode: MaskMode) -> String {
    if value.is_empty() {
        return String::new();
    }
    match mode {
        MaskMode::Reveal => value.to_string(),
        MaskMode::HideAll => MASK_STR.to_string(),
        MaskMode::Smart => {
            // 0. Feature-flag env vars starting with `FLIPPER_` are exempt from Smart masking.
            if key.starts_with("FLIPPER_") {
                return value.to_string();
            }

            // 1. If it's a JSON object/array, selectively mask sensitive fields
            //    (e.g. `secret` in ESCHER_KEY_POOL) and connection strings inside JSON.
            let trimmed = value.trim();
            if (trimmed.starts_with('{') || trimmed.starts_with('['))
                && let Ok(mut parsed) = serde_json::from_str::<Value>(trimmed)
            {
                let key_is_escher = normalize_name(key).contains("escher");
                let key_is_sensitive = !key_is_escher && is_sensitive_name(key);
                mask_json_value(&mut parsed, key_is_sensitive);
                return serde_json::to_string(&parsed).unwrap_or_else(|_| MASK_STR.to_string());
            }

            // 2. Connection strings: mask password (when `user:pass`) or single authstring.
            if let Some(masked) = mask_connection_string(value) {
                return masked;
            }

            // 3. Sensitive env-var key names or high-confidence secret value formats
            //    (PEM private keys, AWS/GitHub/Slack/Stripe tokens, etc.).
            if is_sensitive_name(key) || value_looks_like_secret(value) {
                return MASK_STR.to_string();
            }

            // 4. Otherwise show as-is.
            value.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_masks_connection_string_password_only() {
        let out = mask_value_for_display(
            "DATABASE_URL",
            "postgres://app:s3cr3t@db.example.test:5432/appdb",
            MaskMode::Smart,
        );
        assert_eq!(out, "postgres://app:••••@db.example.test:5432/appdb");
    }

    #[test]
    fn smart_masks_connection_string_empty_user_password() {
        let out = mask_value_for_display(
            "REDIS_URL",
            "redis://:s3cr3t@cache.example.test:6379/0",
            MaskMode::Smart,
        );
        assert_eq!(out, "redis://:••••@cache.example.test:6379/0");
    }

    #[test]
    fn smart_masks_connection_string_single_authstring() {
        assert_eq!(
            mask_value_for_display(
                "API_URL",
                "https://my-auth-token@example.com/api",
                MaskMode::Smart,
            ),
            "https://••••@example.com/api"
        );
        assert_eq!(
            mask_value_for_display(
                "REDIS_URL",
                "redis://supersecret@localhost:6379/0",
                MaskMode::Smart,
            ),
            "redis://••••@localhost:6379/0"
        );
        assert_eq!(
            mask_value_for_display(
                "DATABASE_URL",
                "postgres://authstring@db.example.test:5432/appdb?sslmode=require",
                MaskMode::Smart,
            ),
            "postgres://••••@db.example.test:5432/appdb?sslmode=require"
        );
        assert_eq!(
            mask_value_for_display(
                "REPO_URL",
                "git+https://ghp_xxx@github.com/org/repo.git",
                MaskMode::Smart,
            ),
            "git+https://••••@github.com/org/repo.git"
        );
        assert_eq!(
            mask_value_for_display(
                "SERVICE_URL",
                "https://authonly@example.com",
                MaskMode::Smart
            ),
            "https://••••@example.com"
        );
    }

    #[test]
    fn smart_does_not_falsely_mask_non_authstring_at_signs() {
        assert_eq!(
            mask_value_for_display("SUPPORT_EMAIL", "alice@example.com", MaskMode::Smart),
            "alice@example.com"
        );
        assert_eq!(
            mask_value_for_display("BASE_URL", "https://example.com/api/v1", MaskMode::Smart),
            "https://example.com/api/v1"
        );
        assert_eq!(
            mask_value_for_display(
                "PROFILE_URL",
                "https://example.com/@user/profile",
                MaskMode::Smart,
            ),
            "https://example.com/@user/profile"
        );
        assert_eq!(
            mask_value_for_display(
                "CALLBACK_URL",
                "https://example.com/path?email=a@b.com",
                MaskMode::Smart,
            ),
            "https://example.com/path?email=a@b.com"
        );
        assert_eq!(mask_connection_string("https://@example.com/api"), None);
    }

    #[test]
    fn smart_masks_escher_key_pool_secret_field_only() {
        let raw =
            r#"[{"keyId":"billing_storefront_v1","secret":"super_secret_123","acceptOnly":0}]"#;
        let out = mask_value_for_display("ESCHER_KEY_POOL", raw, MaskMode::Smart);
        assert!(out.contains("billing_storefront_v1"));
        assert!(out.contains("\"secret\":\"••••\""));
        assert!(!out.contains("super_secret_123"));
    }

    #[test]
    fn smart_masks_tokens_and_api_keys_but_leaves_plain_config_visible() {
        assert_eq!(
            mask_value_for_display("API_KEY", "demo-123", MaskMode::Smart),
            "••••••••"
        );
        assert_eq!(
            mask_value_for_display("LEGACY_TOKEN", "tok_001", MaskMode::Smart),
            "••••••••"
        );
        assert_eq!(
            mask_value_for_display("LOG_LEVEL", "warn", MaskMode::Smart),
            "warn"
        );
        assert_eq!(
            mask_value_for_display("MAX_CONCURRENCY", "32", MaskMode::Smart),
            "32"
        );
        // FLIPPER_* feature-flag env vars are ignored by Smart masking even if their name contains sensitive words
        assert_eq!(
            mask_value_for_display("FLIPPER_API_TOKEN", "enabled", MaskMode::Smart),
            "enabled"
        );
        assert_eq!(
            mask_value_for_display("FLIPPER_SECRET_FLAG", "true", MaskMode::HideAll),
            "••••••••"
        );
    }

    #[test]
    fn mode_rotation_and_hide_all_and_reveal() {
        assert_eq!(MaskMode::Smart.next(), MaskMode::Reveal);
        assert_eq!(MaskMode::Reveal.next(), MaskMode::HideAll);
        assert_eq!(MaskMode::HideAll.next(), MaskMode::Smart);

        assert_eq!(
            mask_value_for_display("LOG_LEVEL", "warn", MaskMode::HideAll),
            "••••••••"
        );
        assert_eq!(
            mask_value_for_display("API_KEY", "demo-123", MaskMode::Reveal),
            "demo-123"
        );
    }
}
