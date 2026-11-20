# Contributing to Hollow

Thanks for wanting to help. This document is the short path from a clone to a
reviewable pull request.

## Prerequisites

- Rust **1.96** (the repo ships a `rust-toolchain.toml`; `rustup` will pick it
  up automatically).
- Optional: [`just`](https://github.com/casey/just) for the recipes in `Justfile`.

```sh
git clone https://github.com/DxrkCxt/hollow.git
cd hollow
cargo test --workspace
```

## Layout

All crates live under [`crates/`](crates/README.md). The `hollow` crate is the
binary and the umbrella re-export; everything else is an internal library.
Do not introduce cycles.

Embedded dimension codecs stay in `crates/hollow-world/resources/`. The default
`config.yml` template (and `settings/` examples) live in `crates/hollow-server/resources/`.

## Development loop

```sh
just fmt          # cargo fmt --all
just lint         # clippy, warnings denied
just test         # unit + integration + doctests
just check        # all of the above
```

Equivalent cargo commands are listed in the `Justfile`.

Please:

- Keep a pull request to **one** change. Split refactors from behaviour.
- Match the surrounding style. `rustfmt` is the authority on formatting.
- Add or extend tests for anything you change. Protocol and text crates already
  have table-style unit tests — follow that pattern.
- State **which Minecraft versions** you actually joined with. Hollow covers
  1.7.2 → 26.3. Note any feature-specific version limits in your change.
- Do not add a dependency without a reason that cannot be met by what we
  already have.

## Commit messages

Imperative, present tense, scoped if it helps:

```
Move workspace members under crates/
Add rustfmt check to CI
Fix Velocity modern forwarding on 1.20.5
```

## Reporting issues

Use the GitHub issue templates. Include `hollow --version`, the client version,
the proxy/forwarding type if any, and a minimal `config.yml` or CLI invocation.
Redact secrets.

Security reports go through [SECURITY.md](SECURITY.md), not a public issue.
