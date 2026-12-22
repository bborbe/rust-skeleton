//! Configuration from the environment, resolved once at startup.

use std::net::{IpAddr, SocketAddr};
use std::num::NonZeroU16;
use std::time::Duration;

use clap::Parser;
use serde::Serialize;
use thiserror::Error;
use tracing::level_filters::LevelFilter;

/// The raw values, deliberately all strings: clap stops at the first value it
/// cannot convert, while [`Config::try_from`] reports every problem at once.
#[derive(Debug, Parser)]
#[command(name = "rust-skeleton", about = "Rust microservice skeleton")]
pub struct RawConfig {
    /// IP address to bind
    #[arg(long, env = "HOST", default_value = "0.0.0.0")]
    pub host: String,

    /// Port to bind
    #[arg(long, env = "PORT", default_value = "8080")]
    pub port: String,

    /// error, warn, info or debug
    #[arg(long, env = "LOG_LEVEL", default_value = "info")]
    pub log_level: String,

    /// How long to keep accepting connections after readiness turned 503
    #[arg(long, env = "SHUTDOWN_DELAY_MS", default_value = "10000")]
    pub shutdown_delay_ms: String,

    /// How long in-flight requests may take to finish after the delay
    #[arg(long, env = "SHUTDOWN_TIMEOUT_MS", default_value = "10000")]
    pub shutdown_timeout_ms: String,

    #[arg(long, env = "BUILD_GIT_VERSION", default_value = "dev")]
    pub build_git_version: String,

    #[arg(long, env = "BUILD_GIT_COMMIT", default_value = "none")]
    pub build_git_commit: String,

    #[arg(long, env = "BUILD_DATE", default_value = "unknown")]
    pub build_date: String,
}

/// Build metadata, injected at image build time and served on `/version`, so
/// that a running pod can be traced back to a commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BuildInfo {
    pub version: String,
    pub commit: String,
    pub date: String,
}

/// `delay + timeout` must stay below the pod's `terminationGracePeriodSeconds`,
/// or the pod is SIGKILLed mid-drain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShutdownConfig {
    pub delay: Duration,
    pub timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub address: SocketAddr,
    pub log_level: LevelFilter,
    pub shutdown: ShutdownConfig,
    pub build: BuildInfo,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigProblem {
    #[error("invalid HOST: {0:?} is not an IP address")]
    Host(String),
    #[error("invalid PORT: {0:?} is not a number from 1 to 65535")]
    Port(String),
    #[error("invalid LOG_LEVEL: {0:?} is not one of error, warn, info, debug")]
    LogLevel(String),
    #[error("invalid SHUTDOWN_DELAY_MS: {0:?} is not a number of milliseconds")]
    ShutdownDelay(String),
    #[error("invalid SHUTDOWN_TIMEOUT_MS: {0:?} is not a number of milliseconds")]
    ShutdownTimeout(String),
}

impl TryFrom<RawConfig> for Config {
    type Error = Vec<ConfigProblem>;

    /// Collects every problem, so that one restart shows all of them.
    fn try_from(raw: RawConfig) -> Result<Self, Self::Error> {
        let host = raw.host.parse::<IpAddr>().ok();
        let port = raw.port.parse::<NonZeroU16>().ok();
        let log_level = parse_log_level(&raw.log_level);
        let delay = parse_millis(&raw.shutdown_delay_ms);
        let timeout = parse_millis(&raw.shutdown_timeout_ms);

        if let (Some(host), Some(port), Some(log_level), Some(delay), Some(timeout)) =
            (host, port, log_level, delay, timeout)
        {
            return Ok(Self {
                address: SocketAddr::new(host, port.get()),
                log_level,
                shutdown: ShutdownConfig { delay, timeout },
                build: BuildInfo {
                    version: raw.build_git_version,
                    commit: raw.build_git_commit,
                    date: raw.build_date,
                },
            });
        }

        let mut problems = Vec::new();
        if host.is_none() {
            problems.push(ConfigProblem::Host(raw.host));
        }
        if port.is_none() {
            problems.push(ConfigProblem::Port(raw.port));
        }
        if log_level.is_none() {
            problems.push(ConfigProblem::LogLevel(raw.log_level));
        }
        if delay.is_none() {
            problems.push(ConfigProblem::ShutdownDelay(raw.shutdown_delay_ms));
        }
        if timeout.is_none() {
            problems.push(ConfigProblem::ShutdownTimeout(raw.shutdown_timeout_ms));
        }
        Err(problems)
    }
}

fn parse_log_level(value: &str) -> Option<LevelFilter> {
    match value.to_ascii_lowercase().as_str() {
        "error" => Some(LevelFilter::ERROR),
        "warn" => Some(LevelFilter::WARN),
        "info" => Some(LevelFilter::INFO),
        "debug" => Some(LevelFilter::DEBUG),
        _ => None,
    }
}

fn parse_millis(value: &str) -> Option<Duration> {
    value.parse().ok().map(Duration::from_millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw() -> RawConfig {
        RawConfig {
            host: "127.0.0.1".into(),
            port: "8080".into(),
            log_level: "info".into(),
            shutdown_delay_ms: "5".into(),
            shutdown_timeout_ms: "7".into(),
            build_git_version: "v1.2.3".into(),
            build_git_commit: "abc".into(),
            build_date: "today".into(),
        }
    }

    #[test]
    fn valid_values_are_converted() {
        let config = Config::try_from(RawConfig {
            log_level: "WARN".into(),
            ..raw()
        })
        .unwrap();
        assert_eq!(config.address, "127.0.0.1:8080".parse().unwrap());
        assert_eq!(config.log_level, LevelFilter::WARN);
        assert_eq!(config.shutdown.delay, Duration::from_millis(5));
        assert_eq!(config.shutdown.timeout, Duration::from_millis(7));
        assert_eq!(config.build.version, "v1.2.3");
    }

    #[test]
    fn every_problem_is_reported_at_once() {
        let problems = Config::try_from(RawConfig {
            host: "nowhere".into(),
            port: "0".into(),
            log_level: "loud".into(),
            shutdown_delay_ms: "-1".into(),
            shutdown_timeout_ms: String::new(),
            ..raw()
        })
        .unwrap_err();
        assert_eq!(
            problems,
            [
                ConfigProblem::Host("nowhere".into()),
                ConfigProblem::Port("0".into()),
                ConfigProblem::LogLevel("loud".into()),
                ConfigProblem::ShutdownDelay("-1".into()),
                ConfigProblem::ShutdownTimeout(String::new()),
            ]
        );
    }
}
