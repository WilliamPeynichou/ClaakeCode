//! Claude subscription quota, read from the endpoint Claude Code uses for `/usage`.

use claakecode_core::quota::{parse_rfc3339_ms, QuotaWindow, SubscriptionQuota};
use claakecode_core::{AppError, Result};
use serde_json::Value;

use crate::{cli_version, Credential};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const USAGE_BETA: &str = "oauth-2025-04-20";

/// `None` when Claude is not connected with a subscription (API keys have no such quota).
pub async fn fetch_subscription_quota(http: &reqwest::Client, now_ms: i64) -> Result<Option<SubscriptionQuota>> {
    let Some(credential) = Credential::load_default()? else { return Ok(None) };
    if !credential.is_oauth() {
        return Ok(None);
    }
    let token = credential.bearer_or_key(http).await?;
    let response = http
        .get(USAGE_URL)
        .header("authorization", format!("Bearer {token}"))
        .header("anthropic-beta", USAGE_BETA)
        .header("user-agent", cli_version::user_agent())
        .send()
        .await
        .map_err(|err| AppError::Network(format!("claude usage: {err}")))?;
    let status = response.status();
    if !status.is_success() {
        return Err(AppError::Provider(format!("claude usage returned {status}")));
    }
    let body: Value = response.json().await.map_err(|err| AppError::Decode(format!("claude usage: {err}")))?;
    Ok(Some(SubscriptionQuota { provider: "anthropic".into(), plan: None, windows: parse_windows(&body), fetched_at_ms: now_ms }))
}

/// `five_hour`, `seven_day` and scoped weekly windows such as `seven_day_opus`.
fn parse_windows(body: &Value) -> Vec<QuotaWindow> {
    let Some(object) = body.as_object() else { return Vec::new() };
    let mut windows: Vec<QuotaWindow> = object
        .iter()
        .filter_map(|(key, value)| {
            let (id, minutes) = if key == "five_hour" {
                ("5h".to_string(), 300)
            } else if let Some(scope) = key.strip_prefix("seven_day") {
                (format!("7d{}", scope), 10_080)
            } else {
                return None;
            };
            let used_percent = value.get("utilization")?.as_f64()?;
            let resets_at_ms = value.get("resets_at").and_then(Value::as_str).and_then(parse_rfc3339_ms);
            Some(QuotaWindow { id, used_percent, window_minutes: Some(minutes), resets_at_ms })
        })
        .collect();
    windows.sort_by_key(|w| (w.id != "5h", w.id != "7d", w.id.clone()));
    windows
}

#[cfg(test)]
mod tests {
    use super::parse_windows;

    #[test]
    fn reads_five_hour_weekly_and_scoped_windows() {
        let body = serde_json::json!({
            "five_hour": { "utilization": 42.0, "resets_at": "2026-12-12T18:00:00+00:00" },
            "seven_day": { "utilization": 12.5, "resets_at": null },
            "seven_day_opus": { "utilization": 3.0 },
            "seven_day_sonnet": null,
            "extra_usage": { "is_enabled": false }
        });
        let windows = parse_windows(&body);
        let ids: Vec<_> = windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["5h", "7d", "7d_opus"]);
        assert_eq!(windows[0].used_percent, 42.0);
        assert_eq!(windows[0].resets_at_ms, Some(1_797_098_400_000));
        assert_eq!(windows[1].window_minutes, Some(10_080));
    }
}
