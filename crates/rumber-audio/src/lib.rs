//! Audio output engine: turns `rumber-dsp` noise into a playing stream.
//!
//! [`Engine`] lives on the main thread and decides when a stream should exist.
//! [`render`] runs on the audio thread and fills buffers. They share only
//! [`Params`], a set of atomics, so the audio thread never waits for a lock.

mod backend;
mod cpal_backend;
mod engine;
#[cfg(feature = "test-support")]
mod fake_backend;
mod params;
mod render;

pub use backend::{AudioBackend, Error, RenderCallback, StreamSetup};
pub use cpal_backend::CpalBackend;
pub use engine::{Engine, State, TEARDOWN_DELAY};
#[cfg(feature = "test-support")]
pub use fake_backend::FakeBackend;
pub use params::{MAX_CUTOFF, MIN_CUTOFF, Params};
pub use render::{FADE_STEP, RenderState, render};
pub use rumber_dsp::NoiseType;
