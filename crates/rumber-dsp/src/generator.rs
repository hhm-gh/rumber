//~ FILE 7 of 11: THE NOISE
//~ The white, pink and brown noise.
//~
//~ Main Rust ideas here: generics with trait requirements, arrays, and borrowing one
//~ field.
//~ `Rng` is the trait for random number generators. `RngExt` adds convenience methods to
//~ them, such as `random_range`, used below.
use rand::{Rng, RngExt};

use crate::{LowPass, NoiseType};

// Output trims, set by ear in the Swift app rather than for equal RMS: most of
// brown's energy is below 200 Hz, where hearing is least sensitive, so matching
// its RMS would make white and pink far louder.
const WHITE_GAIN: f32 = 1.2;
const PINK_GAIN: f32 = 1.5;
const BROWN_GAIN: f32 = 2.5;
const DEFAULT_CUTOFF: f32 = 2_000.0;

/// Generates one channel of noise. Use two, with different seeds, for stereo.
///
/// Samples can exceed ±1.0 (brown peaks near ±2 at the default cutoff), as in
/// the Swift app. The caller applies volume and limits the result.
#[derive(Clone, Debug)]
//~ Generic over `R`, the type of random number generator, so the caller chooses which one
//~ to use.
pub struct NoiseGenerator<R> {
    rng: R,
    sample_rate: f32,
    cutoff: f32,
    //~ An array of exactly 7 numbers, stored directly inside the struct. No separate
    //~ memory is allocated, which matters on the audio thread.
    pink: [f32; 7],
    brown: f32,
    low_pass: LowPass,
}

//~ "For any type `R` that is a random number generator, these are the functions."
impl<R: Rng> NoiseGenerator<R> {
    pub fn new(sample_rate: f32, rng: R) -> Self {
        Self {
            rng,
            sample_rate,
            cutoff: DEFAULT_CUTOFF,
            //~ `[value; count]` makes an array with the same value repeated.
            pink: [0.0; 7],
            brown: 0.0,
            low_pass: LowPass::new(DEFAULT_CUTOFF, sample_rate),
        }
    }

    /// Rebuilds the filter for a new rate, clearing its history.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        if sample_rate != self.sample_rate {
            self.sample_rate = sample_rate;
            self.low_pass = LowPass::new(self.cutoff, sample_rate);
        }
    }

    /// Low-pass cutoff in Hz.
    pub fn set_cutoff(&mut self, cutoff: f32) {
        if cutoff != self.cutoff {
            self.cutoff = cutoff;
            self.low_pass.set_cutoff(cutoff);
        }
    }

    /// Clears all signal history; settings are kept.
    pub fn reset(&mut self) {
        self.pink = [0.0; 7];
        self.brown = 0.0;
        self.low_pass.reset();
    }

    //~ `#[inline]` suggests that the compiler copy this function's body into its callers.
    //~ That saves a call for each of the 96,000 samples a second (48,000 for each of two
    //~ channels).
    #[inline]
    pub fn next_sample(&mut self, noise_type: NoiseType) -> f32 {
        //~ No `_` arm is needed, as all three types are listed. If a fourth is ever
        //~ added, this won't compile until it is handled here.
        match noise_type {
            NoiseType::White => {
                //~ A field and a method may share a name: `self.pink()` below calls the
                //~ method, while `self.pink` is the array.
                let white = self.white();
                self.low_pass.process(white) * WHITE_GAIN
            }
            NoiseType::Pink => {
                let pink = self.pink();
                self.low_pass.process(pink) * PINK_GAIN
            }
            NoiseType::Brown => {
                let brown = self.brown();
                self.low_pass.process(brown) * BROWN_GAIN
            }
        }
    }

    fn white(&mut self) -> f32 {
        //~ `a..=b` is a range that includes `b`; `a..b` leaves it out.
        self.rng.random_range(-1.0..=1.0)
    }

    /// 1/f noise by Paul Kellet's refined method.
    fn pink(&mut self) -> f32 {
        let white = self.white();
        //~ A changeable reference to the array, just to have a shorter name for it.
        //~ Writing to `p[0]` changes `self.pink[0]`.
        let p = &mut self.pink;
        p[0] = 0.99886 * p[0] + white * 0.0555179;
        p[1] = 0.99332 * p[1] + white * 0.0750759;
        p[2] = 0.96900 * p[2] + white * 0.153852;
        p[3] = 0.86650 * p[3] + white * 0.3104856;
        p[4] = 0.55000 * p[4] + white * 0.5329522;
        p[5] = -0.7616 * p[5] - white * 0.016898;
        //~ Add up the array. `::<f32>` tells `sum` which type to produce.
        let sum = p.iter().sum::<f32>() + white * 0.5362;
        p[6] = white * 0.115926;
        sum * 0.11
    }

    /// Integrated white noise; the leak prevents DC drift.
    fn brown(&mut self) -> f32 {
        self.brown = (self.brown + 0.02 * self.white()) * 0.998;
        self.brown
    }
}

//~ The rest of the file is tests, compiled only for `cargo test`.
#[cfg(test)]
mod tests {
    use rand::{SeedableRng, rngs::Xoshiro256PlusPlus};

    use super::*;

    fn generator(sample_rate: f32) -> NoiseGenerator<Xoshiro256PlusPlus> {
        NoiseGenerator::new(sample_rate, Xoshiro256PlusPlus::seed_from_u64(1))
    }

    #[test]
    fn same_seed_gives_same_output() {
        //~ Two variables created in one statement by unpacking a tuple.
        let (mut a, mut b) = (generator(48_000.0), generator(48_000.0));
        for t in NoiseType::ALL {
            //~ Repeat 100 times. `_` because the count itself isn't used.
            for _ in 0..100 {
                assert_eq!(a.next_sample(t), b.next_sample(t));
            }
        }
    }

    #[test]
    fn reset_clears_history() {
        for t in NoiseType::ALL {
            let mut used = generator(48_000.0);
            for _ in 0..1_000 {
                used.next_sample(t);
            }
            used.reset();
            used.rng = Xoshiro256PlusPlus::seed_from_u64(1);
            let mut fresh = generator(48_000.0);
            for _ in 0..100 {
                assert_eq!(used.next_sample(t), fresh.next_sample(t));
            }
        }
    }

    #[test]
    fn sample_rate_change_keeps_cutoff() {
        let mut changed = generator(48_000.0);
        changed.set_cutoff(5_000.0);
        changed.set_sample_rate(44_100.0);
        let mut fresh = generator(44_100.0);
        fresh.set_cutoff(5_000.0);
        for _ in 0..100 {
            assert_eq!(
                changed.next_sample(NoiseType::White),
                fresh.next_sample(NoiseType::White)
            );
        }
    }
}
