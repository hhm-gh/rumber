//~ FILE 4 of 11: THE REAL OUTPUT DEVICE
//~ The real version of the backend interface, which opens the Mac's default output
//~ through `cpal`, a third-party audio crate.
//~
//~ Main Rust ideas here: implementing a trait, `?` on real errors, and cleanup by
//~ dropping a value.
//~ `Ordering::Relaxed` is imported directly so it can be written as just `Relaxed` below.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};

//~ The three names after `traits::` are traits, which are sets of methods (see
//~ backend.rs). A trait's methods can only be called when the trait itself is imported.
//~ That is why these three are imported although their names are never used below: they
//~ supply `default_output_device()`, `build_output_stream()`, `play()` and others.
use cpal::{
    BufferSize, ErrorKind, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::{AudioBackend, Error, StreamSetup};

/// Plays through the system's default output device.
//~ `Default` gives the type a `default()` function that fills every field with its own
//~ default. Here that is `None` for the stream and `false` for the flag.
#[derive(Default)]
pub struct CpalBackend {
    stream: Option<Stream>,
    /// Set from cpal's error callback. Each stream has its own, so a late
    /// report from a closed stream can't affect the next one.
    //~ An `AtomicBool` is a true/false value that several threads can safely read and
    //~ write without a lock. It is in an `Arc` because this struct and the error callback
    //~ both hold it.
    device_changed: Arc<AtomicBool>,
}

//~ "`impl Trait for Type`" provides the methods that the trait asks for.
impl AudioBackend for CpalBackend {
    fn start(&mut self, setup: StreamSetup) -> Result<(), Error> {
        self.stop();
        //~ There may be no output device, so `default_output_device()` returns an
        //~ `Option`. `ok_or` turns `None` into an error, and `?` returns it to the
        //~ caller. The plain text is converted to our `Error` type by the `?`.
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no audio output device")?;
        let sample_rate = device.default_output_config()?.sample_rate();
        //~ Filling in a struct by naming its fields. `sample_rate,` alone is short for
        //~ `sample_rate: sample_rate,`.
        let config = StreamConfig {
            channels: 2,
            sample_rate,
            buffer_size: BufferSize::Default,
        };

        //~ Call the engine's setup function (engine.rs, `start`), now that the sample
        //~ rate is known. We get back the callback that fills buffers. It is `mut`
        //~ because calling it changes the state inside it.
        let mut render = setup(sample_rate);
        self.device_changed = Arc::default();
        let device_changed = Arc::clone(&self.device_changed);
        //~ Two closures are handed to cpal. The first runs on the audio thread for every
        //~ buffer. Its second parameter, timing information, isn't needed, hence `_`. The
        //~ second is called when something goes wrong with the device. `None` means no
        //~ time limit on opening.
        let stream = device.build_output_stream(
            config,
            move |out: &mut [f32], _| render(out),
            move |error| {
                if needs_rebuild(error.kind()) {
                    device_changed.store(true, Relaxed);
                }
            },
            None,
        )?;
        //~ Start the stream, then store it. Keeping it matters: when a `Stream` is
        //~ dropped, it closes. If we didn't store it, the sound would stop when this
        //~ function ended.
        stream.play()?;
        self.stream = Some(stream);
        Ok(())
    }

    fn stop(&mut self) {
        //~ Assigning `None` drops the old `Stream`, and dropping it closes it. Rust runs
        //~ a value's cleanup at the exact moment its owner lets go, so no separate close
        //~ call is needed.
        self.stream = None;
    }

    fn take_device_change(&mut self) -> bool {
        //~ `swap` stores `false` and returns the previous value in one step, so a report
        //~ arriving at the same moment can't be lost.
        self.device_changed.swap(false, Relaxed)
    }
}

/// Whether the stream is dead or on a different device. After `DeviceChanged`
/// it does keep playing, but at the old device's sample rate.
fn needs_rebuild(kind: ErrorKind) -> bool {
    //~ `matches!` is a macro that returns true if the value fits the pattern.
    matches!(
        kind,
        ErrorKind::DeviceChanged | ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated
    )
}
