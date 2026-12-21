//! No sequence of settings may make the output blow up.

use proptest::prelude::*;
use rand::{SeedableRng, rngs::Xoshiro256PlusPlus};
use rumber_dsp::{NoiseGenerator, NoiseType};

/// Well above any real peak (about 2) but far below a runaway filter. The
/// generator itself is not limited to ±1.0; the render callback does that.
const LIMIT: f32 = 8.0;

proptest! {
    #[test]
    fn output_stays_finite_and_bounded(
        seed: u64,
        // Includes the low rates of Bluetooth call profiles, where the cutoff
        // can be above Nyquist.
        sample_rate in prop::sample::select(vec![
            8_000.0f32, 16_000.0, 24_000.0, 32_000.0, 44_100.0, 48_000.0, 96_000.0, 192_000.0,
        ]),
        buffers in prop::collection::vec(
            (prop::sample::select(NoiseType::ALL.to_vec()), 100.0f32..=10_000.0),
            1..40,
        ),
    ) {
        let mut generator = NoiseGenerator::new(sample_rate, Xoshiro256PlusPlus::seed_from_u64(seed));
        for (noise_type, cutoff) in buffers {
            generator.set_cutoff(cutoff);
            for _ in 0..512 {
                let x = generator.next_sample(noise_type);
                prop_assert!(x.is_finite() && x.abs() <= LIMIT, "{noise_type} at {cutoff} Hz: {x}");
            }
        }
    }
}
