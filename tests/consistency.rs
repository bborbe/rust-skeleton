//! Values that live in more than one file and break a deploy when they drift.

#![allow(clippy::expect_used, reason = "helpers outside #[test] functions")]

const DEPLOYMENT: &str = include_str!("../k8s/skeleton-deploy.yaml");
const SERVICE: &str = include_str!("../k8s/skeleton-svc.yaml");
const TOOLCHAIN: &str = include_str!("../rust-toolchain.toml");
const DOCKERFILE: &str = include_str!("../Dockerfile");

/// The rest of the first line that contains `key`, without quotes.
fn value<'a>(text: &'a str, key: &str) -> &'a str {
    let (_, rest) = text.split_once(key).expect(key);
    let line = rest.lines().next().expect(key);
    line.trim().trim_matches(['\'', '"'])
}

fn number(text: &str, key: &str) -> u64 {
    value(text, key).parse().expect(key)
}

/// The value of an entry in the `env` list.
fn env(name: &str) -> &'static str {
    let (_, entry) = DEPLOYMENT
        .split_once(&format!("- name: {name}\n"))
        .expect(name);
    value(entry, "value:")
}

#[test]
fn the_shutdown_fits_into_the_grace_period() {
    let delay: u64 = env("SHUTDOWN_DELAY_MS").parse().unwrap();
    let timeout: u64 = env("SHUTDOWN_TIMEOUT_MS").parse().unwrap();
    let grace = number(DEPLOYMENT, "terminationGracePeriodSeconds:") * 1000;
    assert!(delay + timeout < grace);
}

#[test]
fn the_shutdown_delay_is_long_enough_for_probes_to_drain_the_pod() {
    let (_, probe) = DEPLOYMENT.split_once("readinessProbe:").unwrap();
    let period = number(probe, "periodSeconds:") * 1000;
    let failures = number(probe, "failureThreshold:");
    let delay: u64 = env("SHUTDOWN_DELAY_MS").parse().unwrap();
    assert!(delay >= period * failures);
}

#[test]
fn the_ports_match() {
    let port = env("PORT");
    assert_eq!(value(DEPLOYMENT, "containerPort:"), port);
    assert_eq!(value(DEPLOYMENT, "prometheus.io/port:"), port);
    // By name, so the Service follows the container port.
    assert_eq!(value(DEPLOYMENT, "ports:\n            - name:"), "http");
    assert_eq!(value(SERVICE, "targetPort:"), "http");
}

#[test]
fn the_toolchain_versions_match() {
    let channel = value(TOOLCHAIN, "channel =");
    assert!(DOCKERFILE.contains(&format!(" rust:{channel}-")));
    assert!(channel.starts_with(concat!(env!("CARGO_PKG_RUST_VERSION"), ".")));
}
