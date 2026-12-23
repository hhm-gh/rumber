//~ FILE 6 of 11: FILLING THE BUFFERS (audio thread)
//~ Fills each buffer, applying the volume and fade and limiting the output to ±1.0.
//~
//~ Main Rust ideas here: arrays and slices, `map`, `zip`, and changing values through
//~ references.
//~ `SeedableRng` is a trait; importing it makes `seed_from_u64` available below.
//~ `Xoshiro256PlusPlus` is a small, fast random number generator.
use rand::{SeedableRng, rngs::Xoshiro256PlusPlus};
use rumber_dsp::NoiseGenerator;

use crate::Params;

/// Fade change per frame: a full fade takes 2,000 frames, or 42 ms at 48 kHz.
pub const FADE_STEP: f32 = 0.0005;

/// Everything only the audio thread touches. Each stream gets a new one.
//~ No atomics here: only the audio thread uses this, so plain values are fine.
pub struct RenderState {
    /// Left and right. Separate generators make the stereo real.
    //~ `[T; 2]` is an array of exactly two `T`s. The `<...>` says which random number
    //~ generator the noise generator uses.
    channels: [NoiseGenerator<Xoshiro256PlusPlus>; 2],
    fade: f32,
}

impl RenderState {
    pub fn new(sample_rate: u32, seed: u64) -> Self {
        Self {
            //~ Make an array of two seeds, then use `map` to turn each into a generator,
            //~ giving an array of two generators. `wrapping_add` goes back to 0 past the
            //~ largest number; a plain `+` would panic there in debug builds.
            channels: [seed, seed.wrapping_add(1)].map(|seed| {
                NoiseGenerator::new(sample_rate as f32, Xoshiro256PlusPlus::seed_from_u64(seed))
            }),
            fade: 0.0,
        }
    }
}

/// Fills `out` with interleaved stereo samples within ±1.0. This is the whole
/// audio callback: it must not lock, allocate or block.
//~ A plain function, not a method. It borrows all three things:
//~ - `&Params`: the shared settings, borrowed as shared.
//~ - `&mut RenderState`: this thread's own state, to change.
//~ - `&mut [f32]`: the buffer to fill, provided by the audio system.
pub fn render(params: &Params, state: &mut RenderState, out: &mut [f32]) {
    if params.take_reset() {
        //~ `for x in &mut list` visits each item as a changeable reference. Without
        //~ `&mut`, the loop would try to take the items away from `state`.
        for channel in &mut state.channels {
            channel.reset();
        }
    }
    //~ Read each setting once per buffer. That's often enough to respond immediately, and
    //~ cheaper than reading it for every sample.
    let noise_type = params.noise_type();
    let volume = params.volume();
    let cutoff = params.cutoff();
    let playing = params.is_playing();
    for channel in &mut state.channels {
        channel.set_cutoff(cutoff);
    }

    //~ The buffer is a flat list: left, right, left, right... This views it as pairs.
    //~ `::<2>` (nicknamed the "turbofish") tells a generic function what to use, here the
    //~ group size. `rest` is any leftover sample that doesn't make a pair; it is normally
    //~ empty.
    let (frames, rest) = out.as_chunks_mut::<2>();
    for frame in frames {
        //~ Move the fade one small step up or down for each frame. `.min(1.0)` returns
        //~ the smaller of the two numbers, so the fade never goes above 1; `.max(0.0)`
        //~ keeps it from going below 0.
        state.fade = if playing {
            (state.fade + FADE_STEP).min(1.0)
        } else {
            (state.fade - FADE_STEP).max(0.0)
        };
        let gain = volume * state.fade;
        //~ `iter_mut()` visits the two samples of the frame as changeable references, and
        //~ `zip` pairs each with its generator: left with the first, right with the
        //~ second. Inside the loop, `out` means the single sample and hides the outer
        //~ `out`. Reusing a name like this is called shadowing and is common in Rust.
        for (out, channel) in frame.iter_mut().zip(&mut state.channels) {
            // The generators peak above 1, so at high volume this can clip,
            // as the output device would do anyway.
            //~ `out` is a reference, so `*out = ...` writes to the place it points at:
            //~ the buffer.
            *out = (channel.next_sample(noise_type) * gain).clamp(-1.0, 1.0);
        }
    }
    rest.fill(0.0);
    params.set_fade(state.fade);
}
