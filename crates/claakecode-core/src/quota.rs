//! Subscription quota snapshots (Claude Pro/Max, ChatGPT plans), read from the providers'
//! own usage endpoints. Percentages come from the provider; nothing here is estimated.

use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    /// Stable id: `5h`, `7d`, or a provider scope such as `7d_opus`.
    pub id: String,
    /// 0–100, as reported by the provider.
    pub used_percent: f64,
    pub window_minutes: Option<i64>,
    pub resets_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionQuota {
    pub provider: String,
    pub plan: Option<String>,
    pub windows: Vec<QuotaWindow>,
    pub fetched_at_ms: i64,
}

/// Milliseconds since the epoch for an RFC 3339 timestamp (`2026-12-12T18:00:00.5+01:00`, `…Z`).
pub fn parse_rfc3339_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, rest) = text.split_once(['T', ' '])?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let zone_at = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(zone_at);
    let mut c = clock.split(':');
    let (h, min) = (c.next()?.parse::<i64>().ok()?, c.next()?.parse::<i64>().ok()?);
    let seconds: f64 = c.next().unwrap_or("0").parse().ok()?;
    let offset_min = match zone.chars().next() {
        None | Some('Z' | 'z') => 0,
        Some(sign) => {
            let (zh, zm) = zone[1..].split_once(':').unwrap_or((&zone[1..3.min(zone.len())], &zone[3.min(zone.len())..]));
            let minutes = zh.parse::<i64>().ok()? * 60 + if zm.is_empty() { 0 } else { zm.parse::<i64>().ok()? };
            if sign == '-' { -minutes } else { minutes }
        }
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) { return None; }
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + h * 3600 + (min - offset_min) * 60) * 1000 + (seconds * 1000.0).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::parse_rfc3339_ms;

    #[test]
    fn parses_utc_offsets_and_fractions() {
        assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339_ms("2026-12-12T18:00:00.250+00:00"), Some(1_797_098_400_250));
        assert_eq!(parse_rfc3339_ms("2026-12-12T19:00:00+01:00"), Some(1_797_098_400_000));
        assert_eq!(parse_rfc3339_ms("nope"), None);
    }
}
