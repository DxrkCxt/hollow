# syntax=docker/dockerfile:1
# SPDX-License-Identifier: GPL-3.0-only

# ---------------------------------------------------------------------------
# Builder: compile the `hollow` binary (release) against the workspace.
# BuildKit cache mounts keep the cargo registry and target/ warm across builds.
# ---------------------------------------------------------------------------
FROM rust:1.100-slim-bookworm AS builder
ARG TARGETARCH

WORKDIR /build
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY .cargo .cargo
COPY crates crates

RUN --mount=type=cache,id=cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=hollow-target-${TARGETARCH},target=/build/target \
    cargo build --locked --release --bin hollow && \
    cp target/release/hollow /usr/local/bin/hollow

# ---------------------------------------------------------------------------
# Runtime: a minimal Debian image with just the binary and a non-root user.
# config.yml and settings/ are written into the working dir (/data) on first start.
# ---------------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

# Non-root user; /data holds the generated config.yml, settings/, and any @-referenced secrets.
RUN useradd --system --uid 10001 --user-group hollow \
    && mkdir -p /data \
    && chown hollow:hollow /data

COPY --from=builder /usr/local/bin/hollow /usr/local/bin/hollow

USER hollow
WORKDIR /data
VOLUME ["/data"]

# Embedded default config.yml already binds 0.0.0.0:25567; users may override via
# /data/config.yml, HOLLOW_BIND / HOLLOW_PORT, or CLI flags.
EXPOSE 25567

# Self-contained probe: connects to the configured port (reads the same env), exit 0/1.
HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 \
    CMD ["hollow", "--healthcheck"]

ENTRYPOINT ["hollow"]
