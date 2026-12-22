# CLAUDE.md

Instructions for working on `bborbe/rust-skeleton`.

## What This Is

The template for Rust microservices. New Rust services are cloned from here, so **every change to this repo propagates to every service created afterwards**.

Stack: axum, tokio, tracing (JSON), clap, thiserror, prometheus. Deployed as a container to Kubernetes.

## Coding Guidelines

| Guide                                   | Covers                                                                                  |
| --------------------------------------- | --------------------------------------------------------------------------------------- |
| `coding/docs/rust-quality-guide.md`     | Errors, ownership, unsafe, concurrency                                                  |
| `coding/docs/node-service-guide.md`     | The service contract (config, logs, health, metrics, shutdown); it applies here as well |
| `coding/docs/node-makefile-commands.md` | Target names and include layout shared with the siblings                                 |
| `coding/docs/k8s-manifest-guide.md`     | Manifest conventions                                                                    |
| `coding/docs/git-commit-guide.md`       | Commit workflow                                                                         |

Installed as the `coding` Claude Code plugin.

## Non-Obvious Invariants

The comments in the source explain each one — keep them when editing.

Runtime:

- **Readiness turns 503 first, and the listener stays open for `SHUTDOWN_DELAY_MS`** (`src/server.rs`). Kubernetes removes the pod from the Service endpoints and sends SIGTERM concurrently. Closing the listener right away refuses connections that are still routed here, and no probe could see the 503.
- **`SHUTDOWN_DELAY_MS + SHUTDOWN_TIMEOUT_MS` stays below `terminationGracePeriodSeconds`.** Otherwise the pod is SIGKILLed mid-drain. `tests/consistency.rs` checks the manifest.
- **Readiness failure returns 503, not 500.** 500 reads as an application fault.
- **`/healthz` must never touch an external dependency.** A liveness failure restarts the pod, so a dependency check there turns a downstream blip into a restart of every replica.
- **Metric labels are bounded** (`src/metrics.rs`): the route template, `unmatched` for everything without a route, `other` for unknown methods. Raw values would let one crawler create unlimited time series.
- **The metrics layer is the outermost one and is added last** (`src/router.rs`). A layer covers only the routes added before it, and it has to see the 500 that the panic layer produces.
- **Config fields are strings in `RawConfig`** (`src/config.rs`). With typed fields clap stops at the first invalid value; `Config::try_from` reports all of them.
- **`error`/`warn` go to stderr, the rest to stdout**, and panics are logged as JSON (`src/logging.rs`).
- **`main` calls `shutdown_background`.** Dropping the runtime waits for blocking tasks, which would defeat the shutdown timeout.
- **No `unsafe`; no `unwrap` or `expect` outside tests.** Lints in `Cargo.toml` enforce it.

Build and deploy:

- **The Deployment's image equals the tag that `make build` creates.** Both use `DOCKER_REGISTRY`, `SERVICE` and `BRANCH`. `SERVICE` and `BRANCH` are defined in `Makefile.variables`, because `k8s/Makefile` includes it too. Never set `BRANCH` in `example.env`.
- **The recipes do not source `example.env`; make includes it.** Sourcing would undo an override like `make buca DOCKER_REGISTRY=...` for the manifests only.
- **Every variable in a manifest needs a value** in `example.env` or `Makefile.variables`. `teamvault-cli config parse` renders an unset one as an empty string without an error, so `check-env` in `Makefile.k8s` stops first.
- **`make apply` applies every `k8s/*.yaml`,** committed or not. That is why the Secret example ends in `.yaml.example`.
- **The Rust version is in `rust-toolchain.toml`, `Cargo.toml` and the `Dockerfile`.** `tests/consistency.rs` checks that they match.
- **The Dockerfile cross-compiles instead of emulating amd64.** `cargo` hung under emulation on an ARM Mac. A dependency with C code may need more cross packages in the build stage.
- **`USER` in the Dockerfile is numeric.** `runAsNonRoot` cannot verify a name, and the pod would not start.
- **Prometheus scrapes via pod annotations**, not `ServiceMonitor`. Keep the annotations and `/metrics` together.
- **The Service refers to the container port by name** (`http`).

## Build and Test

```bash
make precommit    # install format test check — run before every commit
make test         # cargo test
make check        # lint formatcheck audit trivy
make run          # cargo run
```

`Cargo.lock` is the build input: the targets use `--locked`. After changing `Cargo.toml`, run `cargo build` once to update it.

## Git Workflow

Feature branch → PR to `master` → merge. Never commit directly to `master`.

`.maintainer.yaml` sets `autoRelease: true` and `changelog: from-commits`: the releaser builds the changelog section from the commit subjects since the last tag, then tags. Use conventional prefixes; `feat:`, `fix:`, `perf:` and `revert:` commits are released, others are not. **Never edit `CHANGELOG.md`, add `## Unreleased` or tag by hand** — a `## Unreleased` heading switches the repo back to the hand-written path.

## When Changing This Repo

- Prefer removing a convention over adding an unexplained one
- A non-obvious invariant gets a comment saying _why_, and an entry above
- New dependencies are a cost paid by every future service; justify them in the PR
- A change to the Makefiles or the service contract that suits the sibling skeletons belongs there as well
