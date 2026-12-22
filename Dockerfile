# Build stage. The version is the one in rust-toolchain.toml, which is not copied:
# rustup would download the components that only development needs.
#
# The compiler runs on the machine's own architecture and cross-compiles for
# amd64. Running it emulated on an ARM machine is slow, and cargo can hang there.
FROM --platform=$BUILDPLATFORM rust:1.100.1-slim-trixie AS builder

ENV CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
# On an amd64 machine the image already has both.
RUN if [ "$(dpkg --print-architecture)" != amd64 ]; then \
        apt-get update \
        && apt-get install -y --no-install-recommends gcc-x86-64-linux-gnu libc6-dev-amd64-cross \
        && rm -rf /var/lib/apt/lists/* \
        && rustup target add x86_64-unknown-linux-gnu; \
    fi

WORKDIR /app

# Build the dependencies against an empty crate first, so that this layer is
# cached until Cargo.toml or Cargo.lock change.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src \
    && touch src/lib.rs \
    && echo 'fn main() {}' > src/main.rs \
    && cargo build --release --locked

COPY src ./src
# Cargo compares modification times, and the copied files may be older than the
# build above.
RUN touch src/lib.rs src/main.rs && cargo build --release --locked

# Runtime stage: glibc and the binary, no shell and no package manager.
FROM gcr.io/distroless/cc-debian13:nonroot
ARG BUILD_GIT_VERSION=dev
ARG BUILD_GIT_COMMIT=none
ARG BUILD_DATE=unknown

LABEL org.opencontainers.image.title="Rust Skeleton"
LABEL org.opencontainers.image.description="Rust microservice skeleton/demonstration project"
LABEL org.opencontainers.image.vendor="Benjamin Borbe"
LABEL org.opencontainers.image.licenses="BSD-2-Clause"
LABEL org.opencontainers.image.source="https://github.com/bborbe/rust-skeleton"
LABEL org.opencontainers.image.documentation="https://github.com/bborbe/rust-skeleton"
LABEL org.opencontainers.image.version="${BUILD_GIT_VERSION}"
LABEL org.opencontainers.image.created="${BUILD_DATE}"
LABEL org.opencontainers.image.revision="${BUILD_GIT_COMMIT}"

COPY --from=builder /app/target/x86_64-unknown-linux-gnu/release/rust-skeleton /usr/local/bin/rust-skeleton

ENV BUILD_GIT_VERSION=${BUILD_GIT_VERSION}
ENV BUILD_GIT_COMMIT=${BUILD_GIT_COMMIT}
ENV BUILD_DATE=${BUILD_DATE}

# Numeric, because runAsNonRoot cannot verify a user name.
USER 65532:65532

EXPOSE 8080

# No HEALTHCHECK: the image has no HTTP client, and Kubernetes ignores it anyway.
# The binary is PID 1 and receives SIGTERM itself.
ENTRYPOINT ["/usr/local/bin/rust-skeleton"]
