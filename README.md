<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# SRP - Survarium Restoration Project

Replacement servers for Survarium (v0.100b): login, lobby, match and server
browser, with the tools to inspect and patch the game. The engine itself is
reconstructed in [vostok](https://github.com/srp-survarium/vostok).

Experimental **v0.21d** support is available separately: a local match server
and native client Matches menu. Start with the
[current status and review guide](docs/v021d/PR-STATUS.txt), then the
[server launch instructions](servers/match-server-021d/README.txt) and
[client build/install instructions](client/021d/README.md).
This server coordinates client simulations; it does not run game physics.

## Quickstart

```sh
nix develop                     # pinned nightly Rust, OpenSSL, nasm
cargo build --workspace
cargo run -p srp                # login, browser, lobby and match in one process
./scripts/dev-bootstrap.sh      # srp in tmux, plus a log window per server
```

`srp` shares one session store between the servers and writes `logs/<server>.log`;
`RUST_LOG` sets the level. The standalone `login-server`, `lobby-server`,
`match-server` and `browser-server` binaries remain for isolated debugging,
without a shared store.

Point the game client at the login server: `survarium.exe -client=<host>:1234`.
To host on another machine, see [docs/hosting.md](docs/hosting.md).
On Windows without Nix, see [docs/windows-setup.md](docs/windows-setup.md).

For retail **0.26g0 build 2777**, use the separate
[development match server and client guide](servers/match-server-026/README.md).
Its native lobby invitation and squad matchmaking flow is still unfinished.

## Layout

- `servers/` - `srp` (all servers in one process), `login-server`, `lobby-server`,
  `match-server`, `browser-server`.
- `crates/` - shared protocol and data code (`survarium`, `vostok`, `binary-config-parser`).
- `scripts/` - tools: `nasm-decompiler` (builds and applies the `survarium.exe`
  patches in `resources/patches/`), `binary-config-cli`, `parse-journal-file`.
- `docs/notes/` - reverse-engineering notes.

## Account database and website

The [account service](servers/account-server/README.md) provides a version-neutral
SQLite database, a private server API, and a static dark server guide with the
community Discord link. It runs independently of the Rust game services:

```sh
python3 servers/account-server/server.py serve
# http://127.0.0.1:8080
```

Python 3.11+ and SQLite 3.38+ are sufficient; no packages or frontend build are
needed. Game-version adapters and verified retail catalogs can be added later.

## Other versions

Two branches for other game versions are merged as history only, since they
rework the 0.100b code in place:

- 0.20e: lobby and match servers for the 0.20e client (`1b38af921`);
- 0.29e: its decompiled engine functions laid out as a source tree
  (`b555d8a73`), removed again with the rest of the decompiled code.

## License

The project's own work is [GPL-3.0-or-later](LICENSE). Survarium and the Vostok
Engine remain their rights holders' property; game files used for development
(the lobby `skills_tree.bin` sample, the server certificates in `certs/`, the
original listings in `resources/patches/*_og.asm`) are not covered by the GPL.
