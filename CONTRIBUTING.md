# Contributing to Knoxframe

A useful bug report tells us what the player did and what changed on screen. If the map stopped loading, say whether it happened at spawn or after you walked out of the recorded area.

## Report a bug

Check the [known limits](README.md#what-works-today) and [existing issues](https://github.com/xhthc/Knoxframe/issues) first. Include:

- The Knoxframe commit (`git rev-parse --short HEAD`), client build and operating system.
- The shortest steps that reproduce the problem, the result you expected and what happened instead.
- Whether the same steps worked on the official server, if you checked.

A few redacted log lines are enough. Keep passwords, IP addresses, player names, raw captures, saves, extracted data and game files out of issues and commits. For security concerns, follow [SECURITY.md](SECURITY.md).

## Test a change

Run these checks from the repository root with stable Rust, rustfmt and Clippy:

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

The default suite skips two tests that read local map data. You can run the other tests without the game. For a live check, follow the [playtest guide](docs/PLAYTEST.md) with your own copy of 42.22.2. Keep all local data under `local/`.

## Send a pull request

Keep the change focused. For a bug fix, add a regression test that fails before the fix. If you change packet handling, update the [protocol notes](docs/PROTOCOL.md) and use synthetic data in committed tests.

Describe what you verified with Rust tests and what you observed with a real client. If you didn't run a playtest, say so. Keep [English](README.md) and [Russian](README.ru.md) instructions in sync when they change.

[Code of conduct](CODE_OF_CONDUCT.md) · [Security policy](SECURITY.md)
