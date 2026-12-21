use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};

use cpal::{
    BufferSize, ErrorKind, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::{AudioBackend, Error, StreamSetup};

/// Plays through the system's default output device.
#[derive(Default)]
pub struct CpalBackend {
    stream: Option<Stream>,
    /// Set from cpal's error callback. Each stream has its own, so a late
    /// report from a closed stream can't affect the next one.
    device_changed: Arc<AtomicBool>,
}

impl AudioBackend for CpalBackend {
    fn start(&mut self, setup: StreamSetup) -> Result<(), Error> {
        self.stop();
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no audio output device")?;
        let sample_rate = device.default_output_config()?.sample_rate();
        let config = StreamConfig {
            channels: 2,
            sample_rate,
            buffer_size: BufferSize::Default,
        };

        let mut render = setup(sample_rate);
        self.device_changed = Arc::default();
        let device_changed = Arc::clone(&self.device_changed);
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
        stream.play()?;
        self.stream = Some(stream);
        Ok(())
    }

    fn stop(&mut self) {
        self.stream = None;
    }

    fn take_device_change(&mut self) -> bool {
        self.device_changed.swap(false, Relaxed)
    }
}

/// Whether the stream is dead or on a different device. After `DeviceChanged`
/// it does keep playing, but at the old device's sample rate.
fn needs_rebuild(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::DeviceChanged | ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated
    )
}
