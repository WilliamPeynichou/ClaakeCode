//! Subscription quotas (5-hour and weekly windows) of Claude and ChatGPT plans.
use claakecode_core::quota::SubscriptionQuota;
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct QuotaResult {
    provider: &'static str,
    /// `None` when the provider is not connected with a subscription.
    quota: Option<SubscriptionQuota>,
    error: Option<String>,
}

fn result(provider: &'static str, fetched: claakecode_core::Result<Option<SubscriptionQuota>>) -> QuotaResult {
    match fetched {
        Ok(quota) => QuotaResult { provider, quota, error: None },
        Err(err) => QuotaResult { provider, quota: None, error: Some(err.to_string()) },
    }
}

#[tauri::command]
pub(super) async fn get_subscription_quotas() -> Result<Vec<QuotaResult>, String> {
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|err| err.to_string())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    let (claude, chatgpt) = tokio::join!(
        claakecode_anthropic::fetch_subscription_quota(&http, now),
        claakecode_openai::fetch_subscription_quota(&http, now),
    );
    Ok(vec![result("anthropic", claude), result("openai", chatgpt)])
}
