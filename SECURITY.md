# Security policy

## Supported versions

Only the latest released `v*` tag and `main` receive security fixes.

## Reporting a vulnerability

Please **do not** open a public issue for anything that could be used to:

- crash or hang the process remotely,
- bypass player-info forwarding (Velocity / BungeeGuard / BungeeCord),
- inject packets that the traffic limiter should have rejected,
- leak secrets (`infoForwarding.secret`, tokens, `@file` contents).

Use [GitHub private vulnerability reporting](https://github.com/DxrkCxt/hollow/security/advisories/new)
on this repository.

Include:

- Hollow version (`hollow --version` or the image digest),
- whether the process is exposed directly or sits behind a proxy,
- a minimal reproduction,
- impact (DoS, auth bypass, info leak, RCE).

You should hear back within a few days. Please give us time to ship a fix
before any public write-up.

## Scope notes

Hollow is a *limbo* server: it implements only the packets needed to log a
client in and keep the connection alive. Features that exist on a full
Minecraft server (command execution from players, world interaction, plugins)
are out of scope and are not treated as vulnerabilities if they are absent.
