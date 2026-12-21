# rumber

A macOS menu bar noise generator (white, pink and brown noise) written in Rust. Right-click the menu bar icon to toggle playback; left-click to open the controls.

**Status:** in progress. The noise generators and the audio engine are done (steps 1 and 2 of the plan), so it can play from the command line; there is no menu bar app yet. See [`docs/conversion-status.md`](docs/conversion-status.md) for what is done and what was found along the way, and [`docs/plan.md`](docs/plan.md) for scope, architecture, testing and the order of work.

rumber is a Rust port of a personal Swift app, which in turn is a fork of **[Hush](https://github.com/RahulPrabha/Hush)** by [Rahul Prabhakar](https://github.com/RahulPrabha), used under the [MIT License](LICENSE). The noise generation and filter design come from his work.

| Path | Contents |
|---|---|
| `docs/plan.md` | Plan: scope, stack, architecture, diagrams, testing, setup, steps |
| `crates/rumber-dsp/` | Noise generators and low-pass filter |
| `crates/rumber-audio/` | Audio engine: playback, fades, device changes; command-line player in `examples/play.rs` |
| `crates/rumber-app/` | Placeholder for the menu bar app |
| `scripts/` | Swift script that measures reference levels from the Swift app |
| `docs/conversion-status.md` | Progress log: actions, tests and findings for each plan step |
| `assets/` | App icon PNGs, to become the `.icns` at bundling time |

## Development

```sh
cargo run --release --example play -- brown --volume 0.3   # play until Enter
cargo test                  # all tests
cargo clippy --all-targets  # lint
cargo bench -p rumber-dsp   # time per 512-frame stereo buffer
```
