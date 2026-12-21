use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use assert_no_alloc::assert_no_alloc;

use crate::{AudioBackend, Error, Params, RenderState, render};

/// How long a stream lives on after `stop()`, so the fade-out can be heard, and
/// how long to wait after a device change, so the system can settle.
pub const TEARDOWN_DELAY: Duration = Duration::from_millis(300);

/// Playback state, as in the diagram in `docs/plan.md` §5. That diagram's
/// "Starting" is missing because opening a stream happens within one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Stopped,
    FadingIn,
    Playing,
    FadingOut,
    Restarting,
}

/// What the main thread has decided. Whether a running stream has finished
/// fading in is known from the audio thread, through [`Params::fade`].
#[derive(Clone, Copy)]
enum Phase {
    Stopped,
    Running,
    /// Fading out; the stream is closed at the given time.
    Stopping(Instant),
    /// The stream was closed and is reopened at the given time.
    Restarting(Instant),
}

/// Starts and stops playback. Has no thread or timer of its own: the caller
/// passes the time in and calls [`Engine::update`] regularly.
pub struct Engine<B> {
    backend: B,
    params: Arc<Params>,
    phase: Phase,
}

impl<B: AudioBackend> Engine<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            params: Arc::default(),
            phase: Phase::Stopped,
        }
    }

    pub fn params(&self) -> &Arc<Params> {
        &self.params
    }

    pub fn state(&self) -> State {
        match self.phase {
            Phase::Stopped => State::Stopped,
            Phase::Running if self.params.fade() < 1.0 => State::FadingIn,
            Phase::Running => State::Playing,
            Phase::Stopping(_) => State::FadingOut,
            Phase::Restarting(_) => State::Restarting,
        }
    }

    /// Starts playback. During a fade-out, turns the same stream back up.
    pub fn play(&mut self) -> Result<(), Error> {
        match self.phase {
            Phase::Running | Phase::Restarting(_) => Ok(()),
            Phase::Stopping(_) => {
                self.params.set_playing(true);
                self.phase = Phase::Running;
                Ok(())
            }
            Phase::Stopped => self.start(),
        }
    }

    /// Fades out; a later [`Engine::update`] closes the stream.
    pub fn stop(&mut self, now: Instant) {
        self.params.set_playing(false);
        match self.phase {
            Phase::Running => self.phase = Phase::Stopping(now + TEARDOWN_DELAY),
            Phase::Restarting(_) => self.phase = Phase::Stopped,
            Phase::Stopped | Phase::Stopping(_) => {}
        }
    }

    pub fn toggle(&mut self, now: Instant) -> Result<(), Error> {
        match self.phase {
            Phase::Running | Phase::Restarting(_) => {
                self.stop(now);
                Ok(())
            }
            Phase::Stopped | Phase::Stopping(_) => self.play(),
        }
    }

    /// Does whatever is due: closes a faded-out stream, or restarts after a
    /// device change. An error means the restart failed and playback stopped.
    pub fn update(&mut self, now: Instant) -> Result<(), Error> {
        match self.phase {
            Phase::Running if self.backend.take_device_change() => {
                self.close();
                self.phase = Phase::Restarting(now + TEARDOWN_DELAY);
            }
            Phase::Stopping(at) if now >= at => {
                self.close();
                self.phase = Phase::Stopped;
            }
            Phase::Restarting(at) if now >= at => return self.start(),
            _ => {}
        }
        Ok(())
    }

    /// When [`Engine::update`] next has timed work to do. Device changes come
    /// without warning and are not included.
    pub fn next_deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::Stopping(at) | Phase::Restarting(at) => Some(at),
            Phase::Stopped | Phase::Running => None,
        }
    }

    fn start(&mut self) -> Result<(), Error> {
        self.params.set_playing(true);
        let params = Arc::clone(&self.params);
        let result = self.backend.start(Box::new(move |sample_rate| {
            let mut state = RenderState::new(sample_rate, seed());
            Box::new(move |out| assert_no_alloc(|| render(&params, &mut state, out)))
        }));
        self.phase = if result.is_ok() {
            Phase::Running
        } else {
            self.params.set_playing(false);
            Phase::Stopped
        };
        result
    }

    fn close(&mut self) {
        self.backend.stop();
        self.params.set_fade(0.0);
    }
}

/// Different noise each time; nothing here needs to be unpredictable.
fn seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_nanos() as u64)
}
