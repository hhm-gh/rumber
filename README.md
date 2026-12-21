# rumber

A macOS menu bar noise generator (white, pink, brown and speech-blocker noise) written in Rust. Right-click the menu bar icon to toggle playback; left-click to open the controls.

**Status:** planning. Nothing is built yet; see [`docs/plan.md`](docs/plan.md) for scope, architecture, testing and the order of work.

rumber is a Rust port of a personal Swift app, which in turn is a fork of **[Hush](https://github.com/RahulPrabha/Hush)** by [Rahul Prabhakar](https://github.com/RahulPrabha), used under the [MIT License](LICENSE). The noise generation and filter design come from his work.

| Path | Contents |
|---|---|
| `docs/plan.md` | Plan: scope, stack, architecture, diagrams, testing, setup, steps |
| `assets/` | App icon PNGs, to become the `.icns` at bundling time |
