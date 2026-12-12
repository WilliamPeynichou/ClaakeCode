//! ChatGPT plan quota (Codex 5-hour and weekly windows), read from the usage endpoint the
//! Codex CLI uses for `/status`.

use claakecode_core::quota::{QuotaWindow, SubscriptionQuota};
use claakecode_core::{AppError, Result};
use serde_json::Value;

use crate::client::{OAUTH_ORIGINATOR, USER_AGENT};
use crate::Credential;

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";

/// `None` when OpenAI is connected with an API key or not at all.
pub async fn fetch_subscription_quota(http: &reqwest::Client, now_ms: i64) -> Result<Option<SubscriptionQuota>> {
    let Some(credential) = Credential::load_default()? else { return Ok(None) };
    if !credential.is_oauth() {
        return Ok(None);
    }
    let bearer = credential.bearer(http).await?;
    let mut request = http
        .get(USAGE_URL)
        .header("authorization", format!("Bearer {}", bearer.token))
        .header("originator", OAUTH_ORIGINATOR)
        .header("user-agent", USER_AGENT);
    if let Some(account_id) = &bearer.account_id {
        request = request.header("chatgpt-account-id", account_id);
    }
    let response = request.send().await.map_err(|err| AppError::Network(format!("chatgpt usage: {err}")))?;
    let status = response.status();
    if !status.is_success() {
        return Err(AppError::Provider(format!("chatgpt usage returned {status}")));
    }
    let body: Value = response.json().await.map_err(|err| AppError::Decode(format!("chatgpt usage: {err}")))?;
    Ok(Some(parse_quota(&body, now_ms)))
}

fn parse_quota(body: &Value, now_ms: i64) -> SubscriptionQuota {
    let mut windows = Vec::new();
    push_windows(&mut windows, &body["rate_limit"], "", now_ms);
    for extra in body["additional_rate_limits"].as_array().into_iter().flatten() {
        if let Some(name) = extra["limit_name"].as_str().filter(|n| !n.trim().is_empty()) {
            push_windows(&mut windows, &extra["rate_limit"], &format!("{}:", name.trim()), now_ms);
        }
    }
    SubscriptionQuota {
        provider: "openai".into(),
        plan: body["plan_type"].as_str().filter(|p| *p != "unknown").map(str::to_string),
        windows,
        fetched_at_ms: now_ms,
    }
}

fn push_windows(out: &mut Vec<QuotaWindow>, rate_limit: &Value, prefix: &str, now_ms: i64) {
    for key in ["primary_window", "secondary_window"] {
        let w = &rate_limit[key];
        let Some(used_percent) = w["used_percent"].as_f64() else { continue };
        let window_minutes = w["limit_window_seconds"].as_i64().map(|s| s / 60);
        let id = match window_minutes {
            Some(300) => "5h".to_string(),
            Some(10_080) => "7d".to_string(),
            Some(m) if m % 60 == 0 => format!("{}h", m / 60),
            Some(m) => format!("{m}m"),
            None => key.trim_end_matches("_window").to_string(),
        };
        let resets_at_ms = w["reset_at"].as_i64().map(|s| s * 1000)
            .or_else(|| w["reset_after_seconds"].as_i64().map(|s| now_ms + s * 1000));
        out.push(QuotaWindow { id: format!("{prefix}{id}"), used_percent, window_minutes, resets_at_ms });
    }
}

#[cfg(test)]
mod tests {
    use super::parse_quota;

    #[test]
    fn reads_primary_secondary_and_additional_limits() {
        let body = serde_json::json!({
            "plan_type": "pro",
            "rate_limit": {
                "allowed": true, "limit_reached": false,
                "primary_window": { "used_percent": 37, "limit_window_seconds": 18000, "reset_after_seconds": 600, "reset_at": 1797098400 },
                "secondary_window": { "used_percent": 9, "limit_window_seconds": 604800, "reset_after_seconds": 60 }
            },
            "additional_rate_limits": [{ "limit_name": "GPT-5.3-Codex-Spark", "metered_feature": "x",
                "rate_limit": { "primary_window": { "used_percent": 2, "limit_window_seconds": 18000, "reset_at": 1797098400 } } }]
        });
        let quota = parse_quota(&body, 1_000);
        assert_eq!(quota.plan.as_deref(), Some("pro"));
        let ids: Vec<_> = quota.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["5h", "7d", "GPT-5.3-Codex-Spark:5h"]);
        assert_eq!(quota.windows[0].used_percent, 37.0);
        assert_eq!(quota.windows[0].resets_at_ms, Some(1_797_098_400_000));
        assert_eq!(quota.windows[1].resets_at_ms, Some(61_000));
    }
}
