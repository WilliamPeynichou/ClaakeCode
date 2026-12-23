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

/// Used share of the five-hour window of this subscription. `None` without one, for example with an API key.
pub(super) async fn five_hour_percent(provider: &str) -> Result<Option<f64>, String> {
    let results = get_subscription_quotas().await?;
    let Some(result) = results.into_iter().find(|result| result.provider == provider) else {
        return Ok(None);
    };
    if let Some(error) = result.error {
        return Err(error);
    }
    let windows = result.quota.map(|quota| quota.windows).unwrap_or_default();
    Ok(windows.iter().find(|window| window.id == "5h").map(|window| window.used_percent))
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
