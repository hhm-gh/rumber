# rumber plan

rumber is a menu bar noise generator for macOS, written in Rust as a single native binary. It is a port of an existing Swift app, the *reference implementation*, which stays in use until rumber reaches parity. Step 1 of §9 is built; this doc covers scope, stack, architecture, control flow and the order of work.

The reference source is the separate Swift repo at `~/code/umber` (`github.com/hhm-gh/umber`), about 1,300 lines in four files: `UmberApp.swift`, `ContentView.swift`, `AudioEngine.swift` and `NoiseGenerator.swift`. Those are the real file and repo names, so they are the only places the old name appears in this doc; everywhere else this doc calls it "the Swift app".

## 1. Goal and scope

Feature parity with the current Swift app, minus its speech blocker:

- Noise types: white, pink, brown.
- True stereo: independent generators for left and right channels.
- Controls: volume, low-pass cutoff (100 Hz – 10 kHz, log slider).
- Click-free fade in and fade out on play/stop.
- Menu bar icon: right-click toggles playback, left-click opens the popover, Space plays/pauses while the popover is open. No Dock icon.
- Settings persist across launches (noise type, volume, cutoff, dark mode).
- Automatic restart when the output device or sample rate changes (e.g. AirPods switching profiles).

Out of scope for v1: the Swift app's speech blocker (dropped by decision, 2026-12-21), localization parity with `Localizable.xcstrings`, App Store sandboxing, platforms other than macOS (the stack allows them later).

## 2. Stack

| Concern | Crate / tool | Replaces |
|---|---|---|
| Menu bar item, click events | `tray-icon` | `NSStatusItem` |
| Event loop, popover window | `winit` (via `eframe`) | `NSApplication` run loop, `NSPopover` |
| Popover UI | `egui` / `eframe` | SwiftUI `ContentView` |
| Audio output | `cpal` (CoreAudio backend) | `AVAudioEngine` + `AVAudioSourceNode` |
| Lock-free parameters | `std::sync::atomic` + `atomic_float` | `@Published` + `didSet` |
| Settings | `serde` + `serde_json` + `directories` | `@AppStorage` (UserDefaults) |
| App bundle | `cargo-bundle` (`LSUIElement = 1`) | Xcode build settings |

## 3. Architecture

A Cargo workspace with three crates, layered so the bottom two have no UI dependency:

- **`rumber-dsp`**: pure signal processing, `no_std`-friendly, no I/O. `NoiseType`, `LowPass`, `NoiseGenerator`. A port of `NoiseGenerator.swift`, fully unit-testable, with two deliberate fixes to the low-pass filter, explained in `conversion-status.md` §1.
- **`rumber-audio`**: owns the cpal output stream. Exposes `Engine { play(), stop(), toggle(), params: Arc<Params> }`. `Params` is a struct of atomics (`AtomicF32` volume, cutoff; `AtomicU8` noise type; `AtomicBool` reset flag and is-playing). The render callback reads these once per buffer and never locks or allocates. Fade state lives inside the callback. On stop, the stream is dropped about 300 ms later, after the fade-out. On a stream error or a default-device change, the engine rebuilds the stream at the new sample rate.
- **`rumber-app`**: the binary. Runs the event loop, creates the tray icon, shows and hides the popover window, draws the egui UI, loads and saves settings, and renders the play/pause tray icon.

This also fixes a latent race in the Swift version: there, `didSet` writes generator fields from the main thread while the render thread reads them. In Rust, the UI only stores atomics, and the render thread alone touches generator state, applying new parameters at buffer boundaries.

### Component diagram

```mermaid
%%{init: {"flowchart": {"rankSpacing": 70, "nodeSpacing": 40}}}%%
flowchart TB
  subgraph app["rumber-app (main thread)"]
    Tray["Tray icon<br/>(tray-icon)"]
    Popover["Popover window<br/>(winit + egui)"]
    Settings["Settings<br/>(serde JSON)"]
    State["App state"]
  end

  subgraph audio["rumber-audio"]
    Engine["Engine<br/>play / stop / restart"]
    Params[("Params<br/>atomics")]
    Callback["Render callback<br/>(audio thread)"]
  end

  subgraph dsp["rumber-dsp"]
    GenL["NoiseGenerator L"]
    GenR["NoiseGenerator R"]
    Filters["LowPass"]
  end

  CoreAudio[["cpal → CoreAudio → output device"]]

  Tray -- "right-click: toggle" --> Engine
  Tray -- "left-click: show/hide" --> Popover
  Popover -- "slider / picker" --> State
  State -- "store" --> Params
  State <--> Settings
  Engine -- "build / drop stream" --> CoreAudio
  Engine -- "is_playing" --> Tray
  Params -- "load per buffer" --> Callback
  Callback --> GenL & GenR
  GenL & GenR --> Filters
  Callback -- "f32 frames × gain × fade" --> CoreAudio
  CoreAudio -. "device changed / error" .-> Engine
```

## 4. Control flow

```mermaid
sequenceDiagram
  actor User
  participant Main as Main thread<br/>(event loop)
  participant Tray as Tray icon
  participant UI as Popover (egui)
  participant Eng as Engine
  participant P as Params (atomics)
  participant RT as Audio thread<br/>(render callback)

  Note over Main: Launch
  Main->>Main: load settings.json (defaults if missing)
  Main->>P: store saved type, volume, cutoff
  Main->>Tray: create icon (paused)

  User->>Tray: right-click
  Tray->>Eng: toggle() → play()
  Eng->>Eng: query device sample rate, build cpal stream
  Eng->>P: reset = true, playing = true
  Eng->>Tray: icon = playing
  loop every buffer
    RT->>P: load params
    RT->>RT: reset generators if flagged, fade toward target
    RT->>RT: generate L/R samples × volume × fade
  end

  User->>Tray: left-click
  Tray->>UI: show window under tray icon
  User->>UI: drag cutoff slider
  UI->>P: store cutoff (Relaxed)
  UI->>Main: save settings (debounced)
  Note over RT: next buffer recomputes filter coefficients

  Note over Eng: Output device changes
  RT-->>Eng: stream error / device-change event
  Eng->>Eng: drop stream, wait 300 ms, rebuild at new rate

  User->>Tray: right-click
  Tray->>Eng: stop()
  Eng->>P: playing = false
  RT->>RT: fade out to 0
  Eng->>Eng: drop stream after 300 ms
```

## 5. State diagrams

### Playback

Mirrors the Swift trio of `shouldBePlaying` (user intent), `isPlaying` (target) and `fadeLevel` (actual gain).

```mermaid
stateDiagram-v2
  [*] --> Stopped
  Stopped --> Starting: play()
  Starting --> FadingIn: stream started
  Starting --> Stopped: build/start error
  FadingIn --> Playing: fade = 1
  FadingIn --> FadingOut: stop()
  Playing --> FadingOut: stop()
  FadingOut --> FadingIn: play()
  FadingOut --> Stopped: fade = 0, stream dropped (~300 ms)
  Playing --> Restarting: device changed
  FadingIn --> Restarting: device changed
  Restarting --> Starting: after 300 ms, still wanted
  Restarting --> Stopped: stop() during restart
```

### Popover

```mermaid
stateDiagram-v2
  [*] --> Hidden
  Hidden --> Shown: left-click tray
  Shown --> Hidden: left-click tray
  Shown --> Hidden: window loses focus
  Shown --> Shown: control changed (repaint)
```

## 6. Swift → Rust mapping

| Swift | Rust |
|---|---|
| `UmberApp.swift`: `@main`, `AppDelegate`, `NSStatusItem` | `rumber-app/src/main.rs`, `tray.rs` |
| `NSPopover` + `NSHostingController` | Borderless, always-on-top winit window positioned from the tray icon rect (`popover.rs`) |
| `ContentView.swift` (SwiftUI) | `ui.rs` (egui), cutoff log mapping in `cutoff.rs` |
| `@AppStorage` | `settings.rs` (JSON in `~/Library/Application Support/rumber/`) |
| `AudioEngine.swift`: `@Published` + `didSet` | `rumber-audio::Params` atomics, egui repaint |
| `AVAudioSourceNode` render block | cpal `build_output_stream` callback |
| `.AVAudioEngineConfigurationChange` | cpal error callback + CoreAudio default-device listener |
| `NoiseGenerator.swift` | `rumber-dsp` (`generator.rs`, `filters.rs`, `noise_type.rs`) |

## 7. Testing

The design makes most of the app testable without speakers or a screen: the DSP is pure, the render callback is a plain function over a buffer, and the engine talks to audio through a small trait. Tests run with `cargo test` locally and on CI (a macOS runner has no audio device, so nothing on CI opens a real stream).

**How `cargo test` works.** Rust has testing built into the language and Cargo, with no separate framework. A function marked `#[test]` is a test; it passes if it returns without panicking, and `assert!`, `assert_eq!` and `assert_ne!` panic with a readable message when a check fails. Unit tests live next to the code they test, in a `#[cfg(test)] mod tests { ... }` block at the bottom of the same file, which is compiled only for tests and can reach private functions. Integration tests go in a crate's `tests/` folder and see only its public API, like an outside user would. Code examples in `///` doc comments are compiled and run as tests too. `cargo test` builds all of these, runs them in parallel and prints a pass/fail summary; in a workspace it tests every crate, `-p rumber-dsp` limits it to one, and a name filter (`cargo test fade`) runs only matching tests. `cargo test --release` runs them optimized, and `cargo bench` runs the benchmarks.

References:

- [The Rust Book, ch. 11: Writing Automated Tests](https://doc.rust-lang.org/book/ch11-00-testing.html): the best introduction; covers unit vs. integration tests and controlling how tests run.
- [The Cargo Book: `cargo test`](https://doc.rust-lang.org/cargo/commands/cargo-test.html): every flag and target selection option.
- [Rust by Example: Testing](https://doc.rust-lang.org/rust-by-example/testing.html): short runnable examples of unit, doc and integration tests.
- [The proptest book](https://proptest-rs.github.io/proptest/): property-based testing, used below.
- [Criterion.rs user guide](https://bheisler.github.io/criterion.rs/book/): statistics-based benchmarking, used below.

**Seams that make this possible.**

- `rumber-dsp` takes its random source as a parameter (a seeded `rand::rngs::Xoshiro256PlusPlus`), so its output is deterministic under test.
- The body of the render callback is a free function, `render(params: &Params, state: &mut RenderState, out: &mut [f32])`. cpal calls it in the app; tests call it directly with a `Vec<f32>`.
- `rumber-audio` uses an `AudioBackend` trait (`start(sample_rate, callback)`, `stop()`, device-change events). The real implementation wraps cpal. A `FakeBackend` in tests drives the callback by hand and can raise a device change on demand.

**Unit tests (`rumber-dsp`).** Filter response against values computed by hand for a known cutoff; `reset()` returns filters to zero state; the cutoff slider's log mapping (`hz(position(x)) ≈ x`, 100 Hz steps, 100 Hz–10 kHz bounds); `NoiseType` round-trips through its settings string.

**Statistical / spectral tests.** Exact samples can't be compared with the Swift app (different RNG), so compare the *character* of the noise instead. Render about 10 seconds per noise type at 48 kHz, take an averaged FFT (Welch's method, via `rustfft`), and check that:

- white is flat within ±1.5 dB across 100 Hz–10 kHz, pink slopes about −3 dB per octave, brown about −6 dB per octave below the cutoff;
- the low-pass is −3 dB at the set cutoff;
- RMS level per type, overall and in eight octave bands, stays within a tolerance of reference values recorded once from the Swift app (`scripts/reference_levels.swift` prints them and can write a WAV per type; the numbers are committed as constants);
- left and right channels are uncorrelated (correlation near 0), which confirms true stereo.

**Property-based tests (`proptest`).** For any parameters in range, and any sequence of parameter changes between buffers, the generator's output contains no NaN or infinity and stays within ±8. It is not limited to ±1.0, because the Swift app's levels exceed that (brown peaks near ±2) and are clipped at the output device; `render` clamps to ±1.0 after applying volume, and step 2 tests that. This catches filter blow-ups when the cutoff is swept quickly, the classic biquad failure mode.

**Render and engine tests (`rumber-audio`, with `FakeBackend`).**

- Fade: after `play()`, gain rises monotonically to 1 over the expected number of frames; after `stop()`, it falls to 0 with no step larger than one fade increment (no clicks).
- The state machine from §5: drive every transition (play, stop during fade-in, play during fade-out, device change while playing, stop during restart, start failure) and assert the resulting state. Each arrow in the diagram becomes a test case.
- Device change: the stream is rebuilt at the new sample rate, and filters are recomputed for it.
- Parameter updates made from another thread while the callback runs are picked up within one buffer.

**Real-time safety.** Wrap the callback in `assert_no_alloc` in debug and test builds, so any allocation on the audio thread fails the test. Add a test that runs `render` in a loop while another thread hammers `Params`, under `cargo test --release`, to shake out races.

**Benchmarks (`criterion`).** Time to render one 512-frame stereo buffer for each noise type, with a budget far below the buffer period (512 frames at 48 kHz is 10.7 ms; aim for under 1% of that). Track this across commits to catch regressions.

**Settings.** Round-trip save and load to a temp directory; a missing, empty, corrupt or older-version file falls back to defaults and never crashes.

**UI tests.** `egui_kittest` can drive the popover headlessly: click the noise-type buttons, drag a slider, and check that the matching `Params` value changed. It can also save snapshot images of the popover in light and dark mode, so visual changes show up in review.

**Manual checks (a checklist in the repo, run before each release).** Things that need real hardware or the macOS UI and are not worth automating:

- right- and left-click on the menu bar icon, on multiple displays and Spaces;
- the popover hides when it loses focus;
- switching output mid-playback: speakers, wired headphones, AirPods (including the switch to the hands-free profile when a call starts), and unplugging a USB DAC;
- sleep and wake while playing;
- an overnight soak test: CPU and memory stay flat in Activity Monitor after 8 hours;
- an A/B listening comparison against the Swift app, one noise type at a time, at matched volume.

### CI on GitHub

What GitHub provides for a public repo, and what to use. rumber is public, so nearly everything is free; plan details change, so check GitHub's current docs before relying on this.

**Free for a public repo, and used:**

- **GitHub Actions** runs the checks on every push to `main`. Standard runners, macOS included, have no minute limit on public repos, so the macOS job could run on every push too. It is still kept to releases and manual runs below because macOS runners are slower to start; move it to every push if the app crate starts breaking between releases.
- **Dependency graph and Dependabot alerts** read `Cargo.lock` and warn when a crate has a known security advisory. Turn on alerts only: Dependabot's update pull requests don't fit a commit-to-`main` workflow, and `cargo deny` in CI already fails the build on advisories.
- **CodeQL code scanning** (default setup, which supports Rust): GitHub's static analysis, free on public repos. It mostly targets web and service security bugs, so expect few findings in an audio app, but it costs nothing to turn on.
- **Secret scanning and push protection**: blocks a push that contains a credential. Worth having on a public repo, since signing and notarization secrets must stay in the Keychain or in Actions secrets, never in files.

**Free, run through Actions with community tools:**

- `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`: style and lint.
- `cargo deny check`: licenses, banned or duplicate crates, and RustSec security advisories.
- `cargo-llvm-cov`: test coverage, kept as a build artifact (or sent to Codecov, free for public repos).
- `cargo miri test -p rumber-dsp`: checks for undefined behavior. Of little use while the code has no `unsafe`; worth adding if the FFI alternative (§11) is ever built.
- `Swatinem/rust-cache`: caches build output between runs, which makes them much faster.

**Skipped:** branch protection and required status checks, which mostly pay off with pull requests, and this repo doesn't use them.

**The workflow.** One file, `.github/workflows/ci.yml`:

```yaml
name: CI
on:
  push: { branches: [main] }
  workflow_dispatch:
  release: { types: [published] }

jobs:
  check:                       # every push, on fast-starting Linux runners
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with: { components: "clippy, rustfmt" }
      - uses: Swatinem/rust-cache@v2
      - run: sudo apt-get install -y libasound2-dev   # cpal's ALSA headers
      - run: cargo fmt --all --check
      - run: cargo clippy -p rumber-dsp -p rumber-audio --all-targets -- -D warnings
      - run: cargo test -p rumber-dsp -p rumber-audio
      - uses: EmbarkStudios/cargo-deny-action@v2

  app:                         # macOS-only crate, only on release or by hand
    if: github.event_name != 'push'
    runs-on: macos-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: cargo test --workspace
      - run: cargo build --release -p rumber-app
```

On Linux, cpal needs the ALSA development headers to build `rumber-audio`, hence the `apt-get` step. An alternative is to put the cpal backend behind a default-on `cpal` Cargo feature and build without it on Linux.

## 8. Project setup: a separate repo

The port lives in its own project and git repo, `~/code/rumber` (public, `github.com/hhm-gh/rumber`), not in a subfolder or branch of the Swift app's repo.

**Why separate.** The two apps share no build: this repo is an Xcode project built by `build.sh`, and the port is a Cargo workspace built by `cargo`. Putting both in one tree would tangle the two toolchains, the `.gitignore`s, the README and the history, for no shared code. A separate repo also keeps the Swift app shippable and its history readable while the port goes through many half-working commits. The Swift app keeps working as the reference implementation and daily driver until the port reaches parity.

**Layout.**

```text
rumber/
├── Cargo.toml            # [workspace] members, shared [workspace.dependencies], release profile
├── Cargo.lock            # committed: this is an application, not a library
├── rust-toolchain.toml   # pin the stable channel and components (clippy, rustfmt)
├── crates/
│   ├── rumber-dsp/       # lib, no I/O, no_std-friendly
│   │   ├── src/          # unit tests in a #[cfg(test)] mod at the bottom of each file
│   │   ├── tests/        # spectrum.rs, properties.rs: public-API tests
│   │   └── benches/      # render.rs: criterion benchmarks
│   ├── rumber-audio/     # lib, depends on rumber-dsp + cpal; examples/play.rs
│   │   ├── src/          # FakeBackend behind the `test-support` feature
│   │   └── tests/        # engine.rs: fade, state machine, device change, threading
│   └── rumber-app/       # bin, depends on rumber-audio + tray-icon + eframe
│       └── tests/        # ui.rs (egui_kittest), snapshots/ for light/dark images
├── assets/               # app icon (.icns) and tray template images, copied from the Swift app
├── docs/
│   ├── plan.md           # this doc
│   ├── conversion-status.md  # progress, tests and findings per step
│   └── manual-tests.md   # pre-release manual checklist (§7)
├── scripts/              # bundle / sign / notarize helpers; Swift script for reference levels
├── .github/workflows/    # ci.yml (§7, CI on GitHub)
├── README.md
├── CLAUDE.md             # short doc map, once docs multiply
└── LICENSE               # MIT, crediting Hush as upstream (see below)
```

**Setup steps.**

1. `git init` the folder (a workspace root has no `cargo new` of its own), then `cargo new --lib crates/rumber-dsp`, `cargo new --lib crates/rumber-audio` and `cargo new crates/rumber-app`, and add the root `Cargo.toml` with `[workspace] resolver = "2"`.
2. Put shared versions in `[workspace.dependencies]` (`cpal`, `eframe`, `tray-icon`, `serde`, `atomic_float`), and have each crate opt in with `dep.workspace = true`, so versions never drift between crates.
3. Release profile: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `panic = "abort"`, since a panic must never unwind through the audio callback.
4. Keep this plan as `docs/plan.md` here; the Swift repo has only a one-line pointer to it, so there is one copy to keep current.
5. Create the public GitHub repo with `gh repo create hhm-gh/rumber --public --source . --push`.
6. Once there is code: add the GitHub Actions workflow and turn on Dependabot alerts, as described in §7, CI on GitHub.

**Licensing and provenance.** The DSP is a port of code from the Hush fork, which is MIT-licensed, so this repo carries the MIT `LICENSE` with its own copyright line first and Hush's copyright line kept, as MIT requires, and the README credits both Hush and this repo as the reference implementation.

**Sharing between the two repos.** Nothing is shared at build time. The things that will be reused are copied once and then owned by `rumber`: the filter and gain constants (ported into `rumber-dsp`), the icon assets, and the bundle identifier. Use a different bundle identifier (e.g. `…rumber`) during development so both apps can be installed and compared side by side, with separate settings, and switch to the final one only if the port replaces the Swift app. If the FFI alternative in §11 is ever chosen, the Swift app would depend on `rumber`'s crates as a git dependency or a prebuilt `staticlib`, and the split already supports that.

## 9. Steps

Each step ends with its tests from §7; a step is done when they pass, not when the feature first works.

1. **Port the DSP.** *(Done; see `conversion-status.md`.)* Set up the repo as in §8, then write `rumber-dsp`. Port the filters and generators line by line.
   - *Tests:* unit tests in each file; `tests/spectrum.rs` (slopes, cutoff, L/R correlation, levels against reference values from the Swift script in `scripts/`); `tests/properties.rs` (proptest: no NaN, output bounded); `benches/render.rs`.
2. **CLI player.** `rumber-audio` plus a `cargo run --example play brown` that plays through cpal, so the audio path is verified with no UI.
   - *Tests:* the `AudioBackend` trait and `FakeBackend`; `tests/engine.rs` for fades and the playback state machine (one test per arrow in §5); `assert_no_alloc` around the callback; the cross-thread stress test. Add `.github/workflows/ci.yml` now, the first point with enough to check.
3. **Tray icon.** `rumber-app` with the tray icon and right-click toggle, and the play/pause icon updating. Hide the Dock icon (activation policy accessory).
   - *Tests:* start `docs/manual-tests.md` with left/right click, multiple displays and Spaces.
4. **Popover.** A borderless egui window anchored under the tray icon, with all controls, a light/dark palette and the equalizer animation.
   - *Tests:* cutoff slider mapping unit tests; `tests/ui.rs` with `egui_kittest` (controls change `Params`) and light/dark snapshots; add hide-on-focus-loss to the manual checklist.
5. **Settings.** Load on launch and save, debounced, on change.
   - *Tests:* round-trip through a temp directory; missing, empty, corrupt and older-version files fall back to defaults.
6. **Device changes.** Restart on a device or sample-rate change.
   - *Tests:* `FakeBackend` device-change tests (rebuild at the new rate, stop during restart); manual checks for AirPods (including the call profile switch), wired headphones, unplugging a USB DAC, and sleep/wake.
7. **Ship.** `cargo-bundle` the `.app` with the icon from `assets/`, then codesign and notarize. Add a launch-at-login option (`smappservice-rs` or a LaunchAgent plist).
   - *Tests:* the full manual checklist, an overnight soak run (CPU and memory flat after 8 hours), and an A/B listening comparison with the Swift app.

## 10. Risks

- **Popover behavior.** winit has no native popover. Placing the window from the tray icon rect and hiding it when it loses focus needs care with multiple displays and Spaces.
- **Tray clicks.** Telling left from right click through `tray-icon` on macOS depends on which crate version ships the click-event API. If needed, fall back to a small `objc2` shim.
- **Real-time safety.** The callback must stay allocation- and lock-free. Recomputing filter coefficients happens on the audio thread only when a parameter has actually changed.
- **Idle cost.** egui must not repaint while the popover is hidden. Animate only when it is visible and audio is playing.

## 11. Alternative: hybrid via FFI

Keep the existing Swift/AppKit/SwiftUI shell and move only `rumber-dsp` and `rumber-audio` into Rust, compiled as a `staticlib` and linked into the Xcode project.

**FFI (foreign function interface)** means calling functions across languages through a shared calling convention, here the C ABI. Rust exports plain C functions with `#[no_mangle] extern "C"` (e.g. `rumber_play()`, `rumber_set_volume(f32)`, `rumber_set_noise_type(u8)`). `cbindgen` generates a C header from them, and Swift imports that header through a bridging header and calls Rust as if it were a C library. Tools such as `swift-bridge` or UniFFI can generate safer, more idiomatic Swift bindings instead of a hand-written C layer.

- **Pros:** keeps the native SwiftUI popover and `NSPopover` behavior; the risky DSP and real-time code gets Rust's safety.
- **Cons:** two toolchains and a more complex build (`cargo` run from an Xcode build phase); `unsafe` at the boundary; less of a learning exercise in Rust UI.

Not chosen for now; it remains the fallback if the popover risk in §10 proves too costly.
