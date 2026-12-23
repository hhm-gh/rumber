//~ FILE 10 of 11: WHAT THE AUDIO CRATE CONTAINS
//~ Only declares what the crate contains.
//~
//~ `lib.rs` is the starting point of a library crate. Other files aren't found
//~ automatically: each needs a `mod` line here.
//! Audio output engine: turns `rumber-dsp` noise into a playing stream.
//!
//! [`Engine`] lives on the main thread and decides when a stream should exist.
//! [`render`] runs on the audio thread and fills buffers. They share only
//! [`Params`], a set of atomics, so the audio thread never waits for a lock.

//~ `mod backend;` means "include backend.rs as a module". Without `pub`, outsiders can't
//~ reach the module itself.
mod backend;
mod cpal_backend;
mod engine;
//~ A feature is an optional part of a crate that is switched on in Cargo.toml. The
//~ pretend device is compiled only when the tests ask for it.
#[cfg(feature = "test-support")]
mod fake_backend;
mod params;
mod render;

//~ `pub use` re-exports names from the private modules. This is the crate's public face:
//~ play.rs can write `rumber_audio::Engine` without knowing which file it is in.
pub use backend::{AudioBackend, Error, RenderCallback, StreamSetup};
pub use cpal_backend::CpalBackend;
pub use engine::{Engine, State, TEARDOWN_DELAY};
#[cfg(feature = "test-support")]
pub use fake_backend::FakeBackend;
pub use params::{MAX_CUTOFF, MIN_CUTOFF, Params};
pub use render::{FADE_STEP, RenderState, render};
//~ Passed on from the other crate, so that users of this one don't need to import both.
pub use rumber_dsp::NoiseType;
