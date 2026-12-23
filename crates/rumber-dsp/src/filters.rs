//~ FILE 8 of 11: THE LOW-PASS FILTER
//~ The low-pass filter, including the Nyquist guard and the thump fix. The filter's code
//~ comes first; everything from `#[cfg(test)]` on is tests.
//~
//~ Main Rust ideas here: `//!` documentation, unpacking arrays, and changing items in a
//~ loop. You don't need to follow the maths to follow the Rust.
//! The low-pass filter behind the cutoff slider.
//!
//! # The Nyquist guard
//!
//! Audio sampled at `sample_rate` can only represent frequencies below half
//! that rate, the Nyquist frequency. The coefficient formula is only valid
//! below it: it uses `tan(π · cutoff / sample_rate)`, which grows without
//! limit as the cutoff approaches Nyquist and turns negative above it. A
//! negative value makes the filter unstable: each output feeds back larger
//! than the last, and within a few hundred samples the signal reaches infinity.
//!
//! This can happen in practice. Bluetooth headsets can drop to 16 kHz during a
//! call, putting Nyquist at 8 kHz, below the 10 kHz top of the cutoff slider.
//! The Swift app blew up there until it got the same guard.
//!
//! So a cutoff above [`MAX_FREQUENCY_RATIO`] of the sample rate is lowered to
//! that limit. A low-pass there passes nearly everything the device can play,
//! which is what a cutoff above Nyquist should mean.
//!
//! At 44.1 and 48 kHz the limit is above the whole slider range, so the guard
//! changes nothing.

//~ `core` is the part of the standard library that works without an operating system.
//~ This crate limits itself to that (see lib.rs, file 11).
use core::f32::consts::PI;

//~ Functions like the tangent aren't in `core`, so they come from the `libm` crate. The
//~ `f` in `tanf` means it works on `f32`.
use libm::tanf;

/// Highest cutoff, as a fraction of the sample rate. Nyquist is 0.5; stopping
/// short of it keeps the tangent moderate (about 6).
const MAX_FREQUENCY_RATIO: f32 = 0.45;

const BUTTERWORTH_Q: f32 = 0.707;

/// Low-pass, 12 dB per octave, −3 dB at the cutoff.
///
/// The frequency response is the same as a standard biquad, but this is a
/// state-variable filter, because the cutoff slider retunes it while it runs.
/// A biquad remembers its last two outputs; if the cutoff suddenly drops, it
/// carries on along the old, steep slope and overshoots into a loud thump. The
/// state here is two integrators, which can be rescaled for a new cutoff.
//~ Not `Copy` this time: a filter has a history, so duplicating it should be a visible
//~ decision, written as `.clone()`.
#[derive(Clone, Debug)]
pub struct LowPass {
    sample_rate: f32,
    /// Coefficients.
    a: [f32; 3],
    /// Integrator gain: how far one sample of input moves an integrator.
    g: f32,
    /// Integrator states: each is its last output plus `g` times its last input.
    state: [f32; 2],
    /// Last integrator outputs: the band-pass and low-pass signals.
    output: [f32; 2],
}

impl LowPass {
    pub fn new(cutoff: f32, sample_rate: f32) -> Self {
        //~ Create the filter with placeholder values, let `set_cutoff` work out the real
        //~ ones, then return it (last line, no semicolon).
        let mut filter = Self {
            sample_rate,
            a: [0.0; 3],
            g: 1.0,
            state: [0.0; 2],
            output: [0.0; 2],
        };
        filter.set_cutoff(cutoff);
        filter
    }

    /// Keeps the signal history. A cutoff too close to or above Nyquist is
    /// clamped; see the module docs.
    pub fn set_cutoff(&mut self, cutoff: f32) {
        //~ This line is the Nyquist guard. It makes a new variable with the same name as
        //~ the parameter (shadowing), so the unlimited value can't be used by mistake
        //~ further down.
        let cutoff = cutoff.min(MAX_FREQUENCY_RATIO * self.sample_rate);
        let g = tanf(PI * cutoff / self.sample_rate);
        let a0 = 1.0 / (1.0 + g * (g + 1.0 / BUTTERWORTH_Q));
        self.a = [a0, g * a0, g * g * a0];
        // Rescale the part of each state that depends on the old gain. Left
        // alone, it is a large jump when the cutoff drops from a high value.
        //~ This loop is the thump fix. `iter_mut()` gives changeable references to the
        //~ two states, and `zip` pairs each with the matching output. `state` is a
        //~ reference, so `*state` reads or writes the value itself. `output` is a plain
        //~ number, because `self.output` was copied rather than borrowed.
        for (state, output) in self.state.iter_mut().zip(self.output) {
            *state = output + (*state - output) * (g / self.g);
        }
        self.g = g;
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        //~ Unpack an array into separate variables. The compiler checks that the counts
        //~ match.
        let [a0, a1, a2] = self.a;
        let [s0, s1] = self.state;
        let v = input - s1;
        let band = a0 * s0 + a1 * v;
        let low = s1 + a1 * s0 + a2 * v;
        //~ Whole arrays can be assigned at once. The final `low`, with no semicolon, is
        //~ the return value.
        self.state = [2.0 * band - s0, 2.0 * low - s1];
        self.output = [band, low];
        low
    }

    /// Clears the signal history and keeps the cutoff.
    pub fn reset(&mut self) {
        self.state = [0.0; 2];
        self.output = [0.0; 2];
    }
}

//~ From here on: tests.
#[cfg(test)]
mod tests {
    use libm::sinf;

    use super::*;

    fn assert_close(actual: &[f32], expected: &[f32]) {
        for (a, e) in actual.iter().zip(expected) {
            //~ Computed decimals are rarely exactly equal, so compare them with a small
            //~ tolerance. `1e-5` is 0.00001. The text after the condition is shown if the
            //~ test fails.
            assert!((a - e).abs() < 1e-5, "{actual:?} != {expected:?}");
        }
    }

    /// Steady-state gain for a sine at `frequency`.
    //~ `impl FnMut(f32) -> f32` as a parameter type means "any closure that takes an
    //~ `f32` and returns one". The tests use it to pass in a filter.
    fn gain(mut process: impl FnMut(f32) -> f32, frequency: f32, sample_rate: f32) -> f32 {
        let n = sample_rate as usize;
        //~ A type can be attached to a number: `0.0f32` is `0.0` as an `f32`.
        let mut peak = 0.0f32;
        for i in 0..2 * n {
            let phase = (i as f64 * frequency as f64 / sample_rate as f64).fract();
            let y = process(sinf((phase * core::f64::consts::TAU) as f32));
            if i >= n {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    // At a quarter of the sample rate sin = 1 and cos = 0, so the expected
    // coefficients can be worked out by hand.

    #[test]
    fn low_pass_matches_the_equivalent_biquad() {
        let mut f = LowPass::new(12_000.0, 48_000.0);
        // As a biquad: alpha = 1 / 1.414 = 0.707214, a0 = 1.707214,
        // b = [0.292875, 0.585750, 0.292875], a = [0, 0.171500].
        //~ `map` runs the closure on each item in order and collects the results in a new
        //~ array.
        let response = [1.0, 0.0, 0.0, 0.0].map(|x| f.process(x));
        assert_close(&response, &[0.292875, 0.585750, 0.242647, -0.100456]);
    }

    #[test]
    fn gain_at_and_around_the_cutoff() {
        let sr = 48_000.0;
        //~ Loop over a list of pairs, unpacking each. This is a common way to write one
        //~ test for several cases.
        for (frequency, expected) in [(100.0, 1.0), (1_000.0, 0.707), (4_000.0, 0.06)] {
            let mut f = LowPass::new(1_000.0, sr);
            let actual = gain(|x| f.process(x), frequency, sr);
            assert!(
                (actual - expected).abs() < 0.005,
                "{actual} at {frequency} Hz"
            );
        }
    }

    #[test]
    fn reset_returns_to_zero_state() {
        let fresh = LowPass::new(1_000.0, 48_000.0);
        //~ An explicit copy, so the two filters can then be compared.
        let mut used = fresh.clone();
        for _ in 0..100 {
            used.process(1.0);
        }
        used.reset();
        //~ Shadowing again: the same filter, now changeable.
        let mut fresh = fresh;
        for i in 0..100 {
            let x = (i % 7) as f32;
            assert_eq!(used.process(x), fresh.process(x));
        }
    }

    #[test]
    fn dropping_the_cutoff_does_not_overshoot() {
        // A square wave through an open filter, then a sudden drop, at every
        // point in the wave. 8 kHz is the hardest case: the open cutoff is at
        // the Nyquist guard's limit.
        for sample_rate in [8_000.0, 16_000.0, 48_000.0] {
            for period in 2..12 {
                for length in 1_000..1_000 + period {
                    let mut f = LowPass::new(10_000.0, sample_rate);
                    for i in 0..length {
                        f.process(if i % period < period / 2 { 1.0 } else { -1.0 });
                    }
                    f.set_cutoff(100.0);
                    for _ in 0..4_800 {
                        let y = f.process(0.0);
                        assert!(y.abs() < 1.5, "{y} at {sample_rate} Hz, period {period}");
                    }
                }
            }
        }
    }

    #[test]
    fn cutoff_above_nyquist_is_clamped_and_stable() {
        let sr = 16_000.0;
        let mut f = LowPass::new(10_000.0, sr);
        let mut limit = LowPass::new(MAX_FREQUENCY_RATIO * sr, sr);
        for i in 0..10_000 {
            let x = if i % 7 < 3 { 1.0 } else { -1.0 };
            let y = f.process(x);
            assert!(y.abs() < 2.0, "{y} at sample {i}");
            assert_eq!(y, limit.process(x));
        }
    }
}
