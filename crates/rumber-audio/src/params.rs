use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::*};

use atomic_float::AtomicF32;
use rumber_dsp::NoiseType;

pub const MIN_CUTOFF: f32 = 100.0;
pub const MAX_CUTOFF: f32 = 10_000.0;

/// Settings shared between the main thread, which writes them, and the audio
/// thread, which reads them once per buffer.
///
/// Every field stands on its own, so relaxed ordering is enough. The exception
/// is `reset`, which must be seen together with the noise type it belongs to.
#[derive(Debug)]
pub struct Params {
    volume: AtomicF32,
    cutoff: AtomicF32,
    /// Index into [`NoiseType::ALL`].
    noise_type: AtomicU8,
    reset: AtomicBool,
    /// Whether the fade is heading up or down.
    playing: AtomicBool,
    /// The fade level, reported back by the audio thread.
    fade: AtomicF32,
}

impl Default for Params {
    /// The Swift app's defaults.
    fn default() -> Self {
        Self {
            volume: AtomicF32::new(0.5),
            cutoff: AtomicF32::new(2_000.0),
            noise_type: AtomicU8::new(index(NoiseType::Brown)),
            reset: AtomicBool::new(false),
            playing: AtomicBool::new(false),
            fade: AtomicF32::new(0.0),
        }
    }
}

fn index(noise_type: NoiseType) -> u8 {
    NoiseType::ALL
        .iter()
        .position(|t| *t == noise_type)
        .expect("ALL lists every type") as u8
}

impl Params {
    pub fn volume(&self) -> f32 {
        self.volume.load(Relaxed)
    }

    /// Sets the volume, limited to 0–1.
    pub fn set_volume(&self, volume: f32) {
        self.volume.store(volume.clamp(0.0, 1.0), Relaxed);
    }

    pub fn cutoff(&self) -> f32 {
        self.cutoff.load(Relaxed)
    }

    /// Sets the low-pass cutoff in Hz, limited to the slider's range.
    pub fn set_cutoff(&self, cutoff: f32) {
        self.cutoff
            .store(cutoff.clamp(MIN_CUTOFF, MAX_CUTOFF), Relaxed);
    }

    pub fn noise_type(&self) -> NoiseType {
        NoiseType::ALL[self.noise_type.load(Relaxed) as usize]
    }

    /// Changes the noise type and has the audio thread start it afresh.
    pub fn set_noise_type(&self, noise_type: NoiseType) {
        let new = index(noise_type);
        if self.noise_type.swap(new, Relaxed) != new {
            self.reset.store(true, Release);
        }
    }

    pub(crate) fn take_reset(&self) -> bool {
        self.reset.swap(false, Acquire)
    }

    /// Whether sound is wanted: true while fading in or playing.
    pub fn is_playing(&self) -> bool {
        self.playing.load(Relaxed)
    }

    pub(crate) fn set_playing(&self, playing: bool) {
        self.playing.store(playing, Relaxed);
    }

    /// Fade level at the end of the last buffer, from 0 to 1.
    pub fn fade(&self) -> f32 {
        self.fade.load(Relaxed)
    }

    pub(crate) fn set_fade(&self, fade: f32) {
        self.fade.store(fade, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_limited_to_their_range() {
        let params = Params::default();
        params.set_volume(1.5);
        assert_eq!(params.volume(), 1.0);
        params.set_volume(-1.0);
        assert_eq!(params.volume(), 0.0);
        params.set_cutoff(1.0);
        assert_eq!(params.cutoff(), MIN_CUTOFF);
        params.set_cutoff(50_000.0);
        assert_eq!(params.cutoff(), MAX_CUTOFF);
    }

    #[test]
    fn only_a_new_noise_type_asks_for_a_reset() {
        let params = Params::default();
        params.set_noise_type(NoiseType::Brown);
        assert!(!params.take_reset());
        params.set_noise_type(NoiseType::White);
        assert_eq!(params.noise_type(), NoiseType::White);
        assert!(params.take_reset());
        assert!(!params.take_reset());
    }
}
