use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::UsageWindow;

/// What one agent knows about the account's limits. Each can be missing: before
/// the first response, after it started over, or without a subscription.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageReport {
    five_hour: Option<UsageWindow>,
    week: Option<UsageWindow>,
}

impl UsageReport {
    pub fn new(five_hour: Option<UsageWindow>, week: Option<UsageWindow>) -> Self {
        UsageReport { five_hour, week }
    }

    /// Reads the JSON Claude Code passes to a status line command.
    pub fn from_status_line(input: &Value) -> Self {
        let window = |name: &str| input.get("rate_limits")?.get(name).and_then(UsageWindow::from_json);
        UsageReport::new(window("five_hour"), window("seven_day"))
    }

    pub fn is_empty(&self) -> bool {
        self.five_hour.is_none() && self.week.is_none()
    }

    pub fn five_hour(&self) -> Option<UsageWindow> {
        self.five_hour
    }

    pub fn week(&self) -> Option<UsageWindow> {
        self.week
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_windows_that_are_there() {
        let full = json!({"rate_limits": {
            "five_hour": {"used_percentage": 23.5, "resets_at": 1738425600},
            "seven_day": {"used_percentage": 41, "resets_at": 1738857600},
        }});
        let at = |s| DateTime::from_timestamp(s, 0).unwrap();
        let expected = UsageReport::new(Some(UsageWindow::new(24.0, at(1738425600))), Some(UsageWindow::new(41.0, at(1738857600))));
        assert_eq!(UsageReport::from_status_line(&full), expected);

        let weekly = json!({"rate_limits": {"seven_day": {"used_percentage": 41, "resets_at": 1738857600}}});
        assert_eq!(UsageReport::from_status_line(&weekly), UsageReport::new(None, expected.week()));
        assert!(UsageReport::from_status_line(&json!({"model": {}})).is_empty());
    }
}
