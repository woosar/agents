use std::fmt;
use std::net::{Ipv4Addr, SocketAddr};
use std::str::FromStr;

/// Where hook processes reach the running TUI: a loopback port plus a random token,
/// so other local programs can't inject status events by accident.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpcEndpoint {
    port: u16,
    token: String,
}

impl IpcEndpoint {
    /// The environment variable that carries the endpoint into each agent's process tree.
    pub const ENV: &'static str = "AGENTS_IPC";
    /// The environment variable that carries the agent's id.
    pub const AGENT_ENV: &'static str = "AGENTS_AGENT_ID";

    pub fn new(port: u16, token: String) -> Self {
        IpcEndpoint { port, token }
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn address(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, self.port))
    }

    /// Reads the endpoint the TUI put into this process's environment.
    pub fn from_env() -> Option<Self> {
        std::env::var(Self::ENV).ok()?.parse().ok()
    }
}

impl fmt::Display for IpcEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.port, self.token)
    }
}

impl FromStr for IpcEndpoint {
    type Err = InvalidEndpoint;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (port, token) = s.split_once(':').ok_or(InvalidEndpoint)?;
        let port = port.parse().map_err(|_| InvalidEndpoint)?;
        if token.is_empty() {
            return Err(InvalidEndpoint);
        }
        Ok(IpcEndpoint { port, token: token.to_string() })
    }
}

/// The environment held something that isn't `<port>:<token>`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InvalidEndpoint;

impl fmt::Display for InvalidEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected <port>:<token>")
    }
}

impl std::error::Error for InvalidEndpoint {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_the_environment_format() {
        let e = IpcEndpoint::new(4711, "tok".into());
        assert_eq!(e.to_string().parse::<IpcEndpoint>().unwrap(), e);
        assert!("4711".parse::<IpcEndpoint>().is_err());
        assert!("x:tok".parse::<IpcEndpoint>().is_err());
        assert!("1:".parse::<IpcEndpoint>().is_err());
    }
}
