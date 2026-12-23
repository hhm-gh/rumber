//~ FILE 5 of 11: THE SHARED SETTINGS
//~ Volume, cutoff, noise type and the playing flag, shared between the main thread and
//~ the audio thread.
//~
//~ Main Rust ideas here: atomics, changing a value through `&self`, writing a trait by
//~ hand, and tests.
//~ The `*` imports everything inside `Ordering`: `Relaxed`, `Acquire`, `Release` and the
//~ rest.
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::*};

use atomic_float::AtomicF32;
use rumber_dsp::NoiseType;

//~ `_` inside a number is only for readability: `10_000.0` is `10000.0`.
pub const MIN_CUTOFF: f32 = 100.0;
pub const MAX_CUTOFF: f32 = 10_000.0;

/// Settings shared between the main thread, which writes them, and the audio
/// thread, which reads them once per buffer.
///
/// Every field stands on its own, so relaxed ordering is enough. The exception
/// is `reset`, which must be seen together with the noise type it belongs to.
//~ An atomic is a value the processor can read or write in one indivisible step, so a
//~ thread never sees a half-written value and never waits for a lock. The audio thread
//~ must never wait, which is why atomics are used here.
#[derive(Debug)]
pub struct Params {
    volume: AtomicF32,
    cutoff: AtomicF32,
    /// Index into [`NoiseType::ALL`].
    //~ There is no atomic version of our own enum, so the noise type is stored as a small
    //~ number, its position in the list. `u8` is an unsigned 8-bit integer (0 to 255).
    noise_type: AtomicU8,
    reset: AtomicBool,
    /// Whether the fade is heading up or down.
    playing: AtomicBool,
    /// The fade level, reported back by the audio thread.
    fade: AtomicF32,
}

//~ In the previous file `Default` was derived. Here it is written by hand, because the
//~ starting values aren't simply zero.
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
    //~ Find the position of the noise type in the list. `*t` follows the reference `t` to
    //~ the value it points at. `position` returns an `Option`; `expect` takes out the
    //~ value, or crashes with this message if there is none. That can't happen here,
    //~ because the list has every type.
    NoiseType::ALL
        .iter()
        .position(|t| *t == noise_type)
        .expect("ALL lists every type") as u8
}

impl Params {
    //~ `load` reads an atomic. `Relaxed` says "just this value; I don't care how it is
    //~ ordered relative to other values".
    pub fn volume(&self) -> f32 {
        self.volume.load(Relaxed)
    }

    /// Sets the volume, limited to 0–1.
    //~ This changes the volume with only `&self`, not `&mut self`. Atomics allow it
    //~ because they are safe to change while shared. With `&mut self`, the two threads
    //~ could not both hold the settings. `clamp` limits the value to the given range.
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
        //~ `[...]` picks an item by position. Positions must be of type `usize`, hence
        //~ `as usize`.
        NoiseType::ALL[self.noise_type.load(Relaxed) as usize]
    }

    /// Changes the noise type and has the audio thread start it afresh.
    pub fn set_noise_type(&self, noise_type: NoiseType) {
        let new = index(noise_type);
        //~ Store the new type and compare it with the old one; ask for a reset only if it
        //~ changed.
        //~
        //~ `Release` here pairs with `Acquire` in `take_reset`. Together they guarantee
        //~ that when the audio thread sees `reset`, it also sees the new noise type
        //~ stored just before it.
        if self.noise_type.swap(new, Relaxed) != new {
            self.reset.store(true, Release);
        }
    }

    //~ `pub(crate)` means visible anywhere in this crate, but not to outside users of it.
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

//~ Tests usually live in the same file as the code. `#[cfg(test)]` compiles this part
//~ only for `cargo test`. `mod tests` is a sub-module, and `use super::*` imports
//~ everything from the file around it, private items included.
#[cfg(test)]
mod tests {
    use super::*;

    //~ `#[test]` marks a function as a test. It passes unless it crashes ("panics").
    //~ `assert_eq!` panics if its two values differ, `assert!` if its condition is false.
    //~ `!x` means "not x".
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
