use std::time::{Duration, Instant};

use super::{AgentStatus, Prompted, StatusChange};

/// Output this recent means the agent is busy (heuristic mode).
const BUSY_WINDOW: Duration = Duration::from_millis(1200);
/// This much silence after being busy means the agent is waiting (heuristic mode).
const QUIET_AFTER: Duration = Duration::from_millis(2500);
/// Output this soon after a keystroke is most likely the echo of that keystroke.
const ECHO_WINDOW: Duration = Duration::from_millis(300);

/// Where the current status comes from. Hooks are exact; once one arrives the
/// heuristics stop for that agent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StatusSource {
    #[default]
    Heuristic,
    Hooks,
}

/// Tracks one agent's status from hook events, its output and its process.
#[derive(Debug, Clone)]
pub struct StatusTracker {
    status: AgentStatus,
    since: Instant,
    source: StatusSource,
    prompted: Prompted,
    last_output: Option<Instant>,
    last_input: Option<Instant>,
}

impl StatusTracker {
    pub fn new(now: Instant) -> Self {
        StatusTracker {
            status: AgentStatus::Starting,
            since: now,
            source: StatusSource::Heuristic,
            prompted: Prompted::NotYet,
            last_output: None,
            last_input: None,
        }
    }

    /// A tracker for an agent that is not running (restored from the last run).
    pub fn exited(now: Instant) -> Self {
        StatusTracker { status: AgentStatus::Exited, ..StatusTracker::new(now) }
    }

    pub fn status(&self) -> AgentStatus {
        self.status
    }

    pub fn since(&self) -> Instant {
        self.since
    }

    pub fn source(&self) -> StatusSource {
        self.source
    }

    pub fn on_input(&mut self, now: Instant) {
        self.last_input = Some(now);
        self.prompted = Prompted::Yes;
    }

    pub fn on_output(&mut self, now: Instant) {
        let echo = self.last_input.is_some_and(|t| now.duration_since(t) < ECHO_WINDOW);
        if !echo {
            self.last_output = Some(now);
        }
    }

    /// Applies a status reported by a hook. Any hook switches the agent to hook mode.
    pub fn on_hook(&mut self, status: Option<AgentStatus>, now: Instant) -> Option<StatusChange> {
        self.source = StatusSource::Hooks;
        let status = status?;
        if status == AgentStatus::Working {
            self.prompted = Prompted::Yes;
        }
        self.set(status, now)
    }

    pub fn on_exit(&mut self, now: Instant) -> Option<StatusChange> {
        self.set(AgentStatus::Exited, now)
    }

    /// Restarts tracking for a relaunched process.
    pub fn restart(&mut self, now: Instant) {
        *self = StatusTracker::new(now);
    }

    /// Heuristic status from output timing; does nothing once hooks report.
    pub fn tick(&mut self, now: Instant) -> Option<StatusChange> {
        if self.source == StatusSource::Hooks || self.status == AgentStatus::Exited {
            return None;
        }
        let quiet_for = now.duration_since(self.last_output?);
        if quiet_for < BUSY_WINDOW {
            self.set(AgentStatus::Working, now)
        } else if quiet_for >= QUIET_AFTER && matches!(self.status, AgentStatus::Working | AgentStatus::Starting) {
            self.set(AgentStatus::Idle, now)
        } else {
            None
        }
    }

    fn set(&mut self, status: AgentStatus, now: Instant) -> Option<StatusChange> {
        if status == self.status {
            return None;
        }
        let change = StatusChange::new(self.status, status, self.prompted);
        self.status = status;
        self.since = now;
        Some(change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn heuristics_go_busy_on_output_and_idle_after_silence() {
        let t0 = Instant::now();
        let mut s = StatusTracker::new(t0);
        s.on_output(at(t0, 10));
        assert_eq!(s.tick(at(t0, 100)).map(|c| c.to()), Some(AgentStatus::Working));
        assert_eq!(s.tick(at(t0, 2000)), None);
        assert_eq!(s.tick(at(t0, 3000)).map(|c| c.to()), Some(AgentStatus::Idle));
    }

    #[test]
    fn keystroke_echo_does_not_count_as_work() {
        let t0 = Instant::now();
        let mut s = StatusTracker::new(t0);
        s.on_input(at(t0, 0));
        s.on_output(at(t0, 50));
        assert_eq!(s.tick(at(t0, 100)), None);
    }

    #[test]
    fn hooks_override_heuristics_for_good() {
        let t0 = Instant::now();
        let mut s = StatusTracker::new(t0);
        let change = s.on_hook(Some(AgentStatus::Working), at(t0, 10)).unwrap();
        assert_eq!(change.to(), AgentStatus::Working);
        s.on_output(at(t0, 20));
        assert_eq!(s.tick(at(t0, 5000)), None);
        let change = s.on_hook(Some(AgentStatus::NeedsInput), at(t0, 6000)).unwrap();
        assert!(change.calls_for_alert());
        assert_eq!(s.source(), StatusSource::Hooks);
    }

    #[test]
    fn exit_wins_and_stops_heuristics() {
        let t0 = Instant::now();
        let mut s = StatusTracker::new(t0);
        s.on_output(at(t0, 10));
        assert!(s.on_exit(at(t0, 20)).is_some());
        assert_eq!(s.tick(at(t0, 30)), None);
        assert_eq!(s.status(), AgentStatus::Exited);
    }
}
