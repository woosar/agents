use std::fmt::Display;

use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One rate limit: how much of it is used and when it starts over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageWindow {
    percent: u8,
    #[serde(with = "chrono::serde::ts_seconds")]
    resets_at: DateTime<Utc>,
}

impl UsageWindow {
    /// Rounds `percent` and clamps it to 0–100.
    pub fn new(percent: f64, resets_at: DateTime<Utc>) -> Self {
        UsageWindow { percent: percent.round().clamp(0.0, 100.0) as u8, resets_at }
    }

    /// Reads `{"used_percentage": 42.5, "resets_at": <unix seconds>}`.
    pub fn from_json(value: &Value) -> Option<Self> {
        let percent = value.get("used_percentage")?.as_f64()?;
        let resets_at = DateTime::from_timestamp(value.get("resets_at")?.as_f64()? as i64, 0)?;
        Some(UsageWindow::new(percent, resets_at))
    }

    pub fn percent(self) -> u8 {
        self.percent
    }

    /// Whether the limit has started over since it was reported.
    pub fn is_over<Tz: TimeZone>(self, now: &DateTime<Tz>) -> bool {
        self.resets_at <= *now
    }

    /// `14:30 · 2h 10m`, with the weekday when it isn't today.
    pub fn reset_label<Tz: TimeZone>(self, now: &DateTime<Tz>) -> String
    where
        Tz::Offset: Display,
    {
        let at = self.resets_at.with_timezone(&now.timezone());
        let format = if at.date_naive() == now.date_naive() { "%H:%M" } else { "%a %H:%M" };
        format!("{} · {}", at.format(format), countdown(self.resets_at.signed_duration_since(now)))
    }
}

/// `3d 4h`, `2h 10m`, `12m`.
fn countdown(left: TimeDelta) -> String {
    let (days, hours, minutes) = (left.num_days(), left.num_hours() % 24, left.num_minutes() % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, _) => format!("{hours}h {minutes}m"),
        (_, _) => format!("{days}d {hours}h"),
    }
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;

    #[test]
    fn reset_times_are_local_and_name_the_day_only_when_needed() {
        let zone = FixedOffset::east_opt(2 * 3600).unwrap();
        // A Monday.
        let now = zone.with_ymd_and_hms(2026, 12, 7, 12, 20, 0).unwrap();
        let resets_in = |left: TimeDelta| UsageWindow::new(1.0, (now + left).to_utc());
        assert_eq!(resets_in(TimeDelta::minutes(130)).reset_label(&now), "14:30 · 2h 10m");
        assert_eq!(resets_in(TimeDelta::minutes(5)).reset_label(&now), "12:25 · 5m");
        assert_eq!(resets_in(TimeDelta::hours(76)).reset_label(&now), "Thu 16:20 · 3d 4h");
        assert!(!resets_in(TimeDelta::seconds(1)).is_over(&now));
        assert!(resets_in(TimeDelta::zero()).is_over(&now));
    }
}
