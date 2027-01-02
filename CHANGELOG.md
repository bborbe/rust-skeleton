# Changelog

All notable changes to this project will be documented in this file.

Please choose versions by [Semantic Versioning](http://semver.org/).

- MAJOR version when you make incompatible API changes,
- MINOR version when you add functionality in a backwards-compatible manner, and
- PATCH version when you make backwards-compatible bug fixes.

## v0.3.0

- **feat** — 131457f re-opt into commit-built changelog sections

## v0.2.1

- fix: Restore hand-written changelog releases by dropping the from-commits opt-in

## v0.2.0

- **feat** — a2ca6c3 opt into commit-built changelog sections

## v0.1.0

- feat: Add the Rust service skeleton — axum service with `/healthz`, `/readiness`, `/version` and `/metrics`, startup-validated configuration, JSON logs, graceful shutdown that keeps accepting connections while readiness reports 503, split Makefiles, multi-stage non-root Dockerfile, k8s manifests and CI
