# AGENTS.md

Command line tool that estimates lost USB audio packets on Linux. Rust, with `serde_json` as the only direct dependency. Commands and source layout are in [BUILDING.md](BUILDING.md), the method in [docs/how-it-works.md](docs/how-it-works.md).

## Conventions

- Branches: work on `development`; `main` only gets tested releases.
- Never claim more than the method shows. It is an estimate, and a clean result isn't proof.
- Verdict rules live in `measure.rs`, and every change to them needs a simulated test.
- Keep README.md short. Details go in `docs/`.

## Traps

- 6 samples per packet is only right at 48 kHz with a 125 µs interval. Always work it out from the rate and interval the kernel reports.
- `pw-play` falls back to the default output if its target is missing, so check that the right card is really running.
- Several altsets are listed per card. Only the one named under `Status: Running` counts.
- The position moves in steps of about a millisecond, so short measurements are noisy.
