pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// Fills one buffer of interleaved stereo samples. Runs on the audio thread.
pub type RenderCallback = Box<dyn FnMut(&mut [f32]) + Send>;

/// Builds the callback once the device's sample rate is known.
pub type StreamSetup = Box<dyn FnOnce(u32) -> RenderCallback>;

/// Where the audio goes: the real device, or a fake one in tests.
pub trait AudioBackend {
    /// Opens a stereo stream on the current default output device, at that
    /// device's sample rate, and starts it. Forgets earlier device changes.
    fn start(&mut self, setup: StreamSetup) -> Result<(), Error>;

    /// Closes the stream, if there is one.
    fn stop(&mut self);

    /// Whether the output device changed or failed since the last call, so
    /// that the stream has to be rebuilt.
    fn take_device_change(&mut self) -> bool;
}
