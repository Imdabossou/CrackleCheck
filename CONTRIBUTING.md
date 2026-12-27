# Contributing to CrackleCheck

Thanks for helping! A few things to know first.

- **Results from other cards** are the most useful thing you can send, clean or not. Open an issue with the full output, the card's name, and what `/proc/asound/cardN/stream0` says while it plays.
- **Bugs:** include your distribution, and your kernel and PipeWire versions.
- **Branches:** open pull requests against `development`. `main` only gets tested releases.
- **Checks:** `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked` must pass.
- **Licence:** contributions are accepted under the project's licence (GPL-3.0-or-later). Third-party code must be GPL-compatible.
- **Security issues:** please report them privately, see [SECURITY.md](SECURITY.md).
