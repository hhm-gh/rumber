use std::sync::{Arc, Mutex, MutexGuard};

use crate::{AudioBackend, Error, RenderCallback, StreamSetup};

/// A pretend output device for tests. Clones share one device, so a test keeps
/// a clone to pull buffers and cause trouble after the engine takes the other.
#[derive(Clone)]
pub struct FakeBackend(Arc<Mutex<Device>>);

struct Device {
    sample_rate: u32,
    broken: bool,
    changed: bool,
    callback: Option<RenderCallback>,
    starts: usize,
}

impl FakeBackend {
    pub fn new(sample_rate: u32) -> Self {
        Self(Arc::new(Mutex::new(Device {
            sample_rate,
            broken: false,
            changed: false,
            callback: None,
            starts: 0,
        })))
    }

    fn device(&self) -> MutexGuard<'_, Device> {
        self.0.lock().unwrap()
    }

    /// Plays `frames` frames and returns them, or `None` without a stream.
    pub fn pull(&self, frames: usize) -> Option<Vec<f32>> {
        let mut out = vec![0.0; frames * 2];
        self.device().callback.as_mut()?(&mut out);
        Some(out)
    }

    /// Switches to a device with this sample rate.
    pub fn change_device(&self, sample_rate: u32) {
        let mut device = self.device();
        device.sample_rate = sample_rate;
        device.changed = true;
    }

    /// Makes `start` fail, or work again.
    pub fn set_broken(&self, broken: bool) {
        self.device().broken = broken;
    }

    pub fn is_open(&self) -> bool {
        self.device().callback.is_some()
    }

    /// How many streams have been opened.
    pub fn starts(&self) -> usize {
        self.device().starts
    }
}

impl AudioBackend for FakeBackend {
    fn start(&mut self, setup: StreamSetup) -> Result<(), Error> {
        let mut device = self.device();
        if device.broken {
            return Err("fake device is broken".into());
        }
        device.changed = false;
        device.callback = Some(setup(device.sample_rate));
        device.starts += 1;
        Ok(())
    }

    fn stop(&mut self) {
        self.device().callback = None;
    }

    fn take_device_change(&mut self) -> bool {
        std::mem::take(&mut self.device().changed)
    }
}
