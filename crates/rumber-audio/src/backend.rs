//~ FILE 3 of 11: THE BACKEND INTERFACE
//~ The small interface between the engine and an output device.
//~
//~ Main Rust ideas here: traits, type aliases, and the kinds of closure.
//~ `type` gives a long type a shorter name; it doesn't create a new one.
//~
//~ `dyn std::error::Error` means "some type that is an error, decided at run time". Its
//~ size isn't known in advance, so it lives in a `Box`. `Send` and `Sync` are promises
//~ about threads: the value may be moved to another thread, and may be shared between
//~ threads.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// Fills one buffer of interleaved stereo samples. Runs on the audio thread.
//~ `dyn FnMut(&mut [f32])` is any closure that takes a buffer of samples. `[f32]` is a
//~ run of `f32` values of any length, and `&mut [f32]` (a "slice") is a borrowed,
//~ writable view of one. `+ Send` is required because the callback is handed to the audio
//~ thread; a closure that isn't safe to move there won't compile.
pub type RenderCallback = Box<dyn FnMut(&mut [f32]) + Send>;

/// Builds the callback once the device's sample rate is known.
//~ Rust sorts closures by how they may be called:
//~ - `Fn`: any number of times, changes nothing it holds.
//~ - `FnMut`: any number of times, may change what it holds (the render callback updates
//~   its state).
//~ - `FnOnce`: only once, because it may give away what it holds (this one hands its data
//~   to the callback it builds).
pub type StreamSetup = Box<dyn FnOnce(u32) -> RenderCallback>;

/// Where the audio goes: the real device, or a fake one in tests.
//~ A `trait` lists methods that a type must provide, like an interface in Java or a
//~ protocol in Swift. The methods here end in `;` because only their signatures are
//~ given. `CpalBackend` in the next file fills them in.
pub trait AudioBackend {
    /// Opens a stereo stream on the current default output device, at that
    /// device's sample rate, and starts it. Forgets earlier device changes.
    fn start(&mut self, setup: StreamSetup) -> Result<(), Error>;

    /// Closes the stream, if there is one.
    //~ No `->` means the function returns nothing, that is, `()`.
    fn stop(&mut self);

    /// Whether the output device changed or failed since the last call, so
    /// that the stream has to be rebuilt.
    fn take_device_change(&mut self) -> bool;
}
