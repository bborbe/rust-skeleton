# rust-skeleton

Rust microservice skeleton — the Rust sibling of [go-skeleton](https://github.com/bborbe/go-skeleton), [python-skeleton](https://github.com/bborbe/python-skeleton) and [node-skeleton](https://github.com/bborbe/node-skeleton), with the same Makefile split, Docker build and k8s deploy flow.

## What you get

|                   |                                                                             |
| ----------------- | --------------------------------------------------------------------------- |
| `/healthz`        | Liveness — is the process alive                                             |
| `/readiness`      | Readiness — should this pod get traffic (503 when not)                      |
| `/version`        | Build version, commit and date baked in at image build                      |
| `/metrics`        | Prometheus, request count and duration per route                            |
| Graceful shutdown | Fails readiness, keeps accepting for a delay, then drains with a hard limit |
| Structured logs   | JSON lines, `error`/`warn` to stderr, the rest to stdout                    |
| `make precommit`  | install, format, test, check                                                |
| `make buca`       | build, upload, clean, apply                                                 |

## Start a new service from it

1. Copy the repository and replace `rust-skeleton` and `rust_skeleton` everywhere (`grep -rn 'rust.skeleton' --exclude-dir=target`). `SERVICE` in `Makefile.variables` names the image for both the build and the Deployment.
2. Set the values in `example.env`.
3. In `k8s/skeleton-deploy.yaml` set `replicas` to 1.
4. Set `INGRESS_HOST`, or delete `k8s/skeleton-ing.yaml`. If the service needs a secret, rename `k8s/skeleton-secret.yaml.example` and follow its comment.

## Quick start

Needed on the machine: Rust with clippy and rustfmt, trivy, and Docker for `make build`. rustup picks the version pinned in `rust-toolchain.toml` by itself; a Homebrew cargo ignores that file and uses its own version.

```bash
make precommit
make run         # http://localhost:8080
```

```bash
curl localhost:8080/healthz     # {"status":"ok"}
curl localhost:8080/readiness   # {"status":"ready"}
curl localhost:8080/version
curl localhost:8080/metrics
```

## Make targets

| Target             | Does                                                                                  |
| ------------------ | ------------------------------------------------------------------------------------- |
| `make precommit`   | `install format test check` — run before every commit                                 |
| `make install`     | fetch the locked dependencies, install `cargo-audit` if the pinned version is missing |
| `make format`      | `cargo fmt --all`                                                                     |
| `make test`        | `cargo test`                                                                          |
| `make check`       | `lint formatcheck audit trivy`                                                        |
| `make lint`        | `cargo clippy --all-targets -- -D warnings`                                           |
| `make formatcheck` | `cargo fmt --all -- --check`                                                          |
| `make audit`       | `cargo audit` against the RustSec advisory database                                   |
| `make trivy`       | filesystem scan: dependency vulns and secret detection                                |
| `make run`         | run with the values of `example.env`                                                  |
| `make clean-local` | remove `target/`                                                                      |
| `make build`       | Docker build for `linux/amd64`, tagged `$(DOCKER_REGISTRY)/$(SERVICE):$(BRANCH)`      |
| `make upload`      | push that tag                                                                         |
| `make clean`       | remove the local image, prune the builder cache                                       |
| `make apply`       | render `k8s/*.yaml` with `teamvault-cli config parse` and apply them                  |
| `make buca`        | build → upload → clean → apply                                                        |

`make -C k8s render` prints the rendered manifests without applying them.

The tag is the branch name, so an apply after a second build of the same branch changes nothing in the Deployment. Restart it to pull the new image: `kubectl rollout restart deployment/rust-skeleton`.

### The audit tool

`make audit` needs `cargo-audit` in the version pinned in `tools.env`. `make install`, and with it `make precommit`, runs `cargo install --locked` when that version is missing. That compiles for a few minutes, once, and puts the binary into `~/.cargo/bin`. CI does the same and caches the result.

## Layout

```
src/main.rs         entrypoint: config, logging, runtime, exit code
src/config.rs       env -> config, validated at startup
src/server.rs       listen, signals, graceful shutdown
src/router.rs       routes, error responses, middleware
src/health.rs       /healthz, /readiness, /version
src/metrics.rs      /metrics and the middleware that feeds it
src/logging.rs      JSON log setup
tests/              shutdown sequence, exit code, values shared between files
k8s/                manifests, applied by `make apply`
```

## Liveness vs readiness

- **`/healthz`** — "is this process alive?" Failing it makes Kubernetes **restart the pod**, so it must not touch any dependency. A liveness probe that checks a database restarts every pod when the database blips.
- **`/readiness`** — "should this pod receive traffic _right now_?" Failing it only removes the pod from the Service endpoints. Dependency checks belong here, and it returns **503**.

## Graceful shutdown

On `SIGTERM` or `SIGINT`:

1. `/readiness` returns 503. The listener stays open for `SHUTDOWN_DELAY_MS`, because Kubernetes sends the signal and removes the pod from the endpoints at the same time, and connections keep arriving for a moment.
2. The listener closes and in-flight requests finish. The process exits 0.
3. If they take longer than `SHUTDOWN_TIMEOUT_MS`, the process exits 1.

Delay plus timeout must stay below the pod's `terminationGracePeriodSeconds`, and the delay should cover `periodSeconds * failureThreshold` of the readiness probe. `tests/consistency.rs` checks both.

## Configuration

| Env                                                     | Default   | Meaning                                                   |
| ------------------------------------------------------- | --------- | --------------------------------------------------------- |
| `HOST`                                                  | `0.0.0.0` | IP address to bind                                        |
| `PORT`                                                  | `8080`    | Port to bind                                              |
| `LOG_LEVEL`                                             | `info`    | `error`, `warn`, `info`, `debug` (logs every request)     |
| `SHUTDOWN_DELAY_MS`                                     | `10000`   | How long to accept connections after readiness turned 503 |
| `SHUTDOWN_TIMEOUT_MS`                                   | `10000`   | Hard cap on the drain that follows                        |
| `BUILD_GIT_VERSION` / `BUILD_GIT_COMMIT` / `BUILD_DATE` | —         | Set at image build, served on `/version`                  |

With an invalid value the service does not start: it logs every problem and exits 1. Each variable also exists as a command line flag, see `--help`.

`example.env` holds the values for `make`. It sets `SHUTDOWN_DELAY_MS=0`, so that Ctrl-C ends `make run` at once.

## Security gates

`make check` runs `cargo audit` and `trivy fs` (vulnerabilities and secrets). Trivy ignores live in `.trivyignore`, one ID per line with a reason.

## Deliberately not included

Kafka, Sentry and a database layer. Add them when a service needs one.

## License

BSD-2-Clause, see [LICENSE](./LICENSE).
