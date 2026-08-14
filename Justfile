# SPDX-License-Identifier: GPL-3.0-only
# Common developer tasks. Install: https://github.com/casey/just
# All recipes also work as the equivalent `cargo …` command.

set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]
set dotenv-load := false

default:
    @just --list

# Format the whole workspace.
fmt:
    cargo fmt --all

# Check formatting without writing.
fmt-check:
    cargo fmt --all -- --check

# Clippy with warnings denied.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Run the full test suite (libs, bins, examples, doctests).
test:
    cargo test --workspace --all-targets
    cargo test --workspace --doc

# Release build of the `hollow` binary.
build:
    cargo build --release --bin hollow

# Format + lint + test. What CI runs, locally.
check: fmt-check lint test

# License / advisory / source audit (requires cargo-deny).
deny:
    cargo deny check
