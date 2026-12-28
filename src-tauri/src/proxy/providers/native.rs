//! DSH and WorkBuddy already speak the upstream protocol. Keep the client's
//! selected provider and let the shared forwarder handle auth, retries and SSE.
use super::{AuthInfo, AuthStrategy, ClaudeAdapter, ProviderAdapter};
use crate::app_config::AppType;
use crate::provider::Provider;
use crate::proxy::ProxyError;
use serde_json::Value;

pub struct NativeAdapter;

/// Resolve WorkBuddy's per-model fields before selecting a key. A model with
/// separate credentials or a different endpoint must not receive the shared pool.
pub fn prepare(
    app: &AppType,
    provider: &mut Provider,
    model: &str,
) -> Result<&'static str, ProxyError> {
    let config = &mut provider.settings_config;
    if *app == AppType::Dsh {
        return match config["api"].as_str() {
            Some("anthropic-messages") => Ok("/v1/messages"),
            Some("openai-responses") => Ok("/responses"),
            Some("openai-completions") => Ok("/chat/completions"),
            _ => Err(ProxyError::ConfigError("Unsupported DSH API".into())),
        };
    }
    let model = model.strip_prefix("custom-local:").unwrap_or(model);
    let entry = config["models"]
        .as_array()
        .and_then(|models| {
            models.iter().find(|entry| {
                entry["id"]
                    .as_str()
                    .is_some_and(|id| id.strip_prefix("custom-local:").unwrap_or(id) == model)
            })
        })
        .ok_or_else(|| ProxyError::InvalidRequest("Unknown WorkBuddy model".into()))?;
    let meta = provider.meta.get_or_insert_with(Default::default);
    meta.is_full_url = Some(true);
    if entry.get("url").is_some() || entry.get("apiKey").is_some() {
        meta.multi_key_config = None;
    }
    let url = entry.get("url").unwrap_or(&config["url"]).clone();
    let key = entry.get("apiKey").unwrap_or(&config["apiKey"]).clone();
    config["url"] = url;
    config["apiKey"] = key;
    Ok("/chat/completions")
}

impl ProviderAdapter for NativeAdapter {
    fn name(&self) -> &'static str {
        "Native"
    }

    fn extract_base_url(&self, provider: &Provider) -> Result<String, ProxyError> {
        let config = &provider.settings_config;
        config
            .pointer("/options/baseURL")
            .or_else(|| config.get("url"))
            .and_then(Value::as_str)
            .filter(|url| !url.contains("/cc-switch/") && !url.contains("${"))
            .map(str::to_owned)
            .ok_or_else(|| ProxyError::ConfigError("Invalid native upstream URL".into()))
    }

    fn extract_auth(&self, provider: &Provider) -> Option<AuthInfo> {
        let config = &provider.settings_config;
        let key = config
            .pointer("/options/apiKey")
            .or_else(|| config.get("apiKey"))?
            .as_str()?;
        let strategy = if config["api"] == "anthropic-messages" {
            AuthStrategy::Anthropic
        } else {
            AuthStrategy::Bearer
        };
        Some(AuthInfo::new(key.to_owned(), strategy))
    }

    fn build_url(&self, base_url: &str, endpoint: &str) -> String {
        let base = base_url.trim_end_matches('/');
        let path = if base.ends_with("/v1") {
            endpoint.strip_prefix("/v1").unwrap_or(endpoint)
        } else {
            endpoint
        };
        format!("{base}{path}")
    }

    fn get_auth_headers(
        &self,
        auth: &AuthInfo,
    ) -> Result<Vec<(http::HeaderName, http::HeaderValue)>, ProxyError> {
        ClaudeAdapter::new().get_auth_headers(auth)
    }
}
