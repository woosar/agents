use std::collections::HashMap;

use super::{UsageReport, UsageWindow};
use crate::agents::AgentId;

/// Whether a number was reported in this run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Freshness {
    /// Remembered from the last run, so possibly outdated.
    #[default]
    Saved,
    Live,
}

/// One limit as it is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsageReading {
    window: UsageWindow,
    freshness: Freshness,
}

impl UsageReading {
    pub fn window(self) -> UsageWindow {
        self.window
    }

    pub fn freshness(self) -> Freshness {
        self.freshness
    }
}

/// The account's current usage, put together from what all agents report.
///
/// An agent only learns new numbers from its own responses, but repeats the old
/// ones on other occasions. So a number counts only when it differs from what
/// the same agent said before.
#[derive(Debug, Clone, Default)]
pub struct UsageMeter {
    five_hour: Option<UsageReading>,
    week: Option<UsageReading>,
    reported: HashMap<AgentId, UsageReport>,
}

impl UsageMeter {
    pub fn restored(saved: UsageReport) -> Self {
        let reading = |window| UsageReading { window, freshness: Freshness::Saved };
        UsageMeter { five_hour: saved.five_hour().map(reading), week: saved.week().map(reading), reported: HashMap::new() }
    }

    pub fn record(&mut self, agent: AgentId, report: UsageReport) {
        let last = self.reported.get(&agent).copied().unwrap_or_default();
        let news = |now: Option<UsageWindow>, before| {
            now.filter(|_| now != before).map(|window| UsageReading { window, freshness: Freshness::Live })
        };
        self.five_hour = news(report.five_hour(), last.five_hour()).or(self.five_hour);
        self.week = news(report.week(), last.week()).or(self.week);
        let known = UsageReport::new(report.five_hour().or(last.five_hour()), report.week().or(last.week()));
        self.reported.insert(agent, known);
    }

    pub fn five_hour(&self) -> Option<UsageReading> {
        self.five_hour
    }

    pub fn week(&self) -> Option<UsageReading> {
        self.week
    }

    /// What to remember for the next run.
    pub fn saved(&self) -> UsageReport {
        UsageReport::new(self.five_hour.map(UsageReading::window), self.week.map(UsageReading::window))
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use super::*;

    fn both(five_hour: f64, week: f64) -> UsageReport {
        let at = DateTime::<Utc>::from_timestamp(1_800_000_000, 0).unwrap();
        UsageReport::new(Some(UsageWindow::new(five_hour, at)), Some(UsageWindow::new(week, at)))
    }

    #[test]
    fn an_idle_agent_repeating_old_numbers_is_ignored() {
        let (busy, idle) = (AgentId::new(1), AgentId::new(2));
        let mut meter = UsageMeter::default();
        meter.record(idle, both(10.0, 5.0));
        meter.record(busy, both(30.0, 8.0));
        meter.record(idle, both(10.0, 5.0));
        assert_eq!(meter.saved(), both(30.0, 8.0));
        // Its 5-hour window ran out; the weekly number is still the old one.
        meter.record(idle, UsageReport::new(None, both(10.0, 5.0).week()));
        assert_eq!(meter.saved(), both(30.0, 8.0));
    }

    #[test]
    fn new_numbers_count_even_when_lower() {
        let mut meter = UsageMeter::restored(both(90.0, 50.0));
        assert_eq!(meter.week().unwrap().freshness(), Freshness::Saved);
        meter.record(AgentId::new(1), both(90.0, 50.0));
        assert_eq!(meter.week().unwrap().freshness(), Freshness::Live);
        meter.record(AgentId::new(1), both(2.0, 1.0));
        assert_eq!(meter.saved(), both(2.0, 1.0));
    }
}
