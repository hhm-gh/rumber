//~ FILE 11 of 11: WHAT THE SOUND CRATE CONTAINS
//~ Only declares what the crate contains.
//! Noise generators and filters: pure signal processing with no I/O, locks or
//! allocation, so everything here is safe to call from an audio callback.
//!
//! Ported from `NoiseGenerator.swift` in the Swift app.

//~ `#![...]`, with the `!`, applies to the whole crate rather than to the next item.
//~ `no_std` means "don't use the full standard library, only `core`". This crate has no
//~ way to open files, start threads or allocate memory by accident, which is what we want
//~ for code that runs on the audio thread.
#![no_std]

//~ The tests do run on a normal computer, so they are allowed the full library.
#[cfg(test)]
extern crate std;

//~ The same pattern as in the audio crate: private modules, with chosen names made
//~ public.
mod filters;
mod generator;
mod noise_type;

pub use filters::LowPass;
pub use generator::NoiseGenerator;
pub use noise_type::{NoiseType, ParseNoiseTypeError};
