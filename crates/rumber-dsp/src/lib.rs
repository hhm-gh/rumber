//! Noise generators and filters: pure signal processing with no I/O, locks or
//! allocation, so everything here is safe to call from an audio callback.
//!
//! Ported from `NoiseGenerator.swift` in the Swift app.

#![no_std]

#[cfg(test)]
extern crate std;

mod filters;
mod generator;
mod noise_type;

pub use filters::LowPass;
pub use generator::NoiseGenerator;
pub use noise_type::{NoiseType, ParseNoiseTypeError};
