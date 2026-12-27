# Building CrackleCheck

## Requirements

- [Rust](https://rustup.rs) (stable)
- Linux. To run it: PipeWire, with `pw-play` and `pw-dump`

## Commands

```sh
cargo run --release -- --list
cargo test --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
```

One test plays silence on a real card, which doesn't have to be a USB one. Give it a card number from `/proc/asound/cards`:

```sh
CRACKLECHECK_CARD=1 cargo test --locked -- --ignored --nocapture
```

CI runs the normal tests on every push. Pushing a `v*` tag publishes a release.

## Source layout

| File | What |
| --- | --- |
| `src/main.rs` | Command line, taking readings, the log |
| `src/card.rs` | Finding USB sound cards and reading `/proc/asound` |
| `src/measure.rs` | The estimate and the verdict. Pure logic, tested with simulated cards |
| `src/silence.rs` | Playing silence through PipeWire |

Results are kept in `~/.local/state/cracklecheck.tsv`.
