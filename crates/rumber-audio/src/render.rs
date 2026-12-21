use rand::{SeedableRng, rngs::Xoshiro256PlusPlus};
use rumber_dsp::NoiseGenerator;

use crate::Params;

/// Fade change per frame: a full fade takes 2,000 frames, or 42 ms at 48 kHz.
pub const FADE_STEP: f32 = 0.0005;

/// Everything only the audio thread touches. Each stream gets a new one.
pub struct RenderState {
    /// Left and right. Separate generators make the stereo real.
    channels: [NoiseGenerator<Xoshiro256PlusPlus>; 2],
    fade: f32,
}

impl RenderState {
    pub fn new(sample_rate: u32, seed: u64) -> Self {
        Self {
            channels: [seed, seed.wrapping_add(1)].map(|seed| {
                NoiseGenerator::new(sample_rate as f32, Xoshiro256PlusPlus::seed_from_u64(seed))
            }),
            fade: 0.0,
        }
    }
}

/// Fills `out` with interleaved stereo samples within ±1.0. This is the whole
/// audio callback: it must not lock, allocate or block.
pub fn render(params: &Params, state: &mut RenderState, out: &mut [f32]) {
    if params.take_reset() {
        for channel in &mut state.channels {
            channel.reset();
        }
    }
    let noise_type = params.noise_type();
    let volume = params.volume();
    let cutoff = params.cutoff();
    let playing = params.is_playing();
    for channel in &mut state.channels {
        channel.set_cutoff(cutoff);
    }

    let (frames, rest) = out.as_chunks_mut::<2>();
    for frame in frames {
        state.fade = if playing {
            (state.fade + FADE_STEP).min(1.0)
        } else {
            (state.fade - FADE_STEP).max(0.0)
        };
        let gain = volume * state.fade;
        for (out, channel) in frame.iter_mut().zip(&mut state.channels) {
            // The generators peak above 1, so at high volume this can clip,
            // as the output device would do anyway.
            *out = (channel.next_sample(noise_type) * gain).clamp(-1.0, 1.0);
        }
    }
    rest.fill(0.0);
    params.set_fade(state.fade);
}
