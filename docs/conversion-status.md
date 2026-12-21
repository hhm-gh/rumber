# rumber conversion status

What has been done, tested and learned while porting the Swift app to Rust. The numbered sections match the steps in `plan.md` §9: the plan says what to do, this doc records what happened.

| Step | Status |
|---|---|
| 1. Port the DSP | Done 2026-12-21 |
| 2. CLI player | Not started |
| 3. Tray icon | Not started |
| 4. Popover | Not started |
| 5. Settings | Not started |
| 6. Device changes | Not started |
| 7. Ship | Not started |

## 1. Port the DSP

"DSP" (digital signal processing) is the part that computes the sound: a stream of numbers, 48,000 per second per channel, that the speakers play. ±1.0 is full scale, the loudest value the output can represent.

### What was done

- Set up the Cargo workspace. `rumber-dsp` is real; `rumber-audio` and `rumber-app` are placeholders for steps 2 and 3.
- Ported the white, pink and brown generators with the same constants and gains as `NoiseGenerator.swift`.
- Rewrote the low-pass filter (the one behind the cutoff slider) to fix two bugs found in the Swift version. See findings A and B.
- Added `scripts/reference_levels.swift`, which runs the real Swift generator and prints its levels for the Rust tests to compare against.
- Ported the speech blocker, then removed it. See finding D.

### Tests

All 19 pass, and `cargo clippy` reports nothing.

| Tests | What they show |
|---|---|
| 10 unit tests (in `src/`) | The low-pass has the right response, resets cleanly, and stays stable in the two situations that break the Swift filter; the generators are repeatable; noise type names survive saving and loading |
| 8 spectral tests (`tests/spectrum.rs`) | White is flat, pink falls 3 dB per octave, brown falls 6; left and right are independent; at 48 kHz and the default cutoff, each noise type is within 0.4 dB of the Swift app overall and within 0.5 dB in each of eight octave bands |
| 1 property test (`tests/properties.rs`) | For random sample rates, noise types and sudden cutoff changes, the output never becomes infinite or exceeds ±8; run with 100,000 random cases |

To check that the tests really guard the fixes, each fix was removed in a scratch copy. Removing the Nyquist guard (A) failed three tests, and removing the rescaling (B) failed one.

Speed: one 512-frame stereo buffer takes about 2.4 µs (white, brown) or 3.7 µs (pink) on the development Mac. The budget is 107 µs.

### Background: why a filter can misbehave

A low-pass filter smooths the signal by mixing each new input with a memory of what it recently produced. That feedback is what makes it work, and also what can go wrong. If the feedback is slightly too strong, each output is bigger than the one before and the signal grows without limit, like a microphone held up to its own speaker. If the filter's settings change suddenly, the memory left from the old settings can be wrong for the new ones.

Finding A is the first problem and finding B is the second. Both were in the Swift app until they were fixed there too, later the same day. The symptoms below describe it before that.

### Finding A: the filter blows up when the cutoff is above what the device can play

**Symptom.** With the device running at 16 kHz and the cutoff slider at 10 kHz, the Swift generator's output runs away to infinity. A single click fed into the Swift filter reaches 281 after 10 samples, 68,000 after 20, and infinity after 162, about 10 milliseconds.

**Cause.** Audio at a given sample rate can only carry frequencies up to half that rate, called the Nyquist frequency. At 48 kHz that is 24 kHz, well above the slider's 10 kHz maximum. At 16 kHz it is only 8 kHz, so a 10 kHz cutoff asks for something that doesn't exist. The formula doesn't reject it; it returns settings whose feedback is too strong.

**When it matters.** Normal output at 44.1 or 48 kHz is safe. Bluetooth headsets can drop to a rate like 16 kHz when a call uses their microphone. This was reproduced by running the Swift generator at 16 kHz, not with real AirPods; that check belongs to step 6.

**Fix.** The "Nyquist guard" in `filters.rs`: a cutoff above 0.45 × the sample rate is lowered to that limit (7.2 kHz on a 16 kHz device). Nothing audible is lost, since the device can play almost nothing above it. At 44.1 and 48 kHz the limit is above the whole slider, so the guard does nothing.

### Finding B: a loud thump when the cutoff drops suddenly

**Symptom.** In the Swift generator, switching the cutoff straight from 10 kHz to 100 Hz on white noise produced a spike with a median peak of 8 times full scale over 200 tries, and 35 times at worst. That is before the volume setting is applied. You would hear a thump or pop. Clicking far down the slider could trigger it; dragging slowly makes smaller jumps.

**Cause.** The Swift filter (a "biquad") remembers its last two outputs, and the difference between them tells it which way the signal is heading and how fast. With a high cutoff the signal moves quickly, so those two values can be far apart. A 100 Hz filter changes direction very slowly, so when it inherits that fast-moving memory it coasts a long way before turning around, like a heavy truck suddenly given a sports car's speed. In one trace, the last two outputs were −0.44 and −1.15; after the switch, with only silence going in, the output swung to −25 within 2 milliseconds.

**Fix, in two parts.**

1. `LowPass` is now a "state-variable" filter. It has the same frequency response, so it sounds the same, but its memory holds signal levels instead of the last two outputs, so there is no old slope to coast on.
2. That alone was not enough. Part of each stored level is scaled by the cutoff, and when the cutoff was above a quarter of the sample rate that part was large enough to cause a smaller spike (about 9 times full scale at an 8 kHz sample rate). `set_cutoff` now rescales that part for the new cutoff.

**How it was found.** The random property test hit it, not a hand-written one. The first failure led to part 1. A longer run of 20,000 cases then failed again and led to part 2. After part 2, 100,000 cases passed. A unit test now repeats the sudden drop at three sample rates, so the check no longer depends on luck.

### Finding C: normal output goes above full scale

**Symptom.** The plan expected the generators to stay within ±1.0. In the Swift app they don't: at 48 kHz, brown noise peaked at about 2.05, and white at about 1.3 with the cutoff at 10 kHz.

**Cause.** This is not a malfunction. The gains were set by ear, and the volume control (0.5 by default) usually brings the peaks down. At high volume, peaks over ±1.0 get cut off at the output, which can add slight distortion.

**What was done.** The levels were kept so rumber sounds the same. The property test allows ±8, which is far above real peaks but still catches a runaway filter.

**Still to do in step 2.** Clamp the final output to ±1.0 after volume, and test it.

### Finding D: the speech blocker's center frequency and Q did nothing

**Symptom.** The plan listed center frequency and Q as controls to port. The Swift app stores both values and sets up a filter with them, but no sound ever goes through that filter, and the popover has no controls for them.

**Related bug.** The speech blocker had its own version of finding A: one of its ten fixed filters sits at 17 kHz, so it blew up to infinity on a 24 kHz device.

**Decision (2026-12-21).** The speech blocker is removed from rumber completely (and later from the Swift app), which settles both points. It does not affect findings A and B: those are in the low-pass filter that white, pink and brown all use, so their fixes are still needed.

### Compared with the Swift app

- The same levels and spectrum, as measured by the tests. A by-ear comparison is part of step 7.

Fixes A and B were then copied back into the Swift app on 2026-12-21, and the speech blocker was removed there too, so both apps now offer the same noise types. The only difference: there, the audio thread retunes the filter when it notices a new cutoff, because the slider writes the value from the main thread.

## 2. CLI player

Not started. Carried over from step 1: clamp the output to ±1.0 after volume (finding C).

## 3. Tray icon

Not started.

## 4. Popover

Not started.

## 5. Settings

Not started.

## 6. Device changes

Not started. Carried over from step 1: check the sample rate real AirPods use during a call, and that playback survives the switch (finding A).

## 7. Ship

Not started.
