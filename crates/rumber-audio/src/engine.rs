//~ FILE 2 of 11: THE ENGINE (main thread)
//~ Play, stop, the fade-out delay, and restarting after a device change. The fixes for
//~ the two bugs we corrected in umber are built in here: see `play` and `start`.
//~
//~ Main Rust ideas here: structs, enums that carry data, `match`, methods, ownership and
//~ borrowing.
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use assert_no_alloc::assert_no_alloc;

//~ `crate` means "this crate", so these names come from other files in rumber-audio.
use crate::{AudioBackend, Error, Params, RenderState, render};

/// How long a stream lives on after `stop()`, so the fade-out can be heard, and
/// how long to wait after a device change, so the system can settle.
//~ `pub` makes an item visible outside this file. Without it, things are private.
pub const TEARDOWN_DELAY: Duration = Duration::from_millis(300);

/// Playback state, as in the diagram in `docs/plan.md` §5. That diagram's
/// "Starting" is missing because opening a stream happens within one call.
//~ An `enum` is a type whose value is exactly one of the listed variants.
//~
//~ `#[derive(...)]` asks the compiler to write common abilities ("traits") for us:
//~ - `Clone` and `Copy`: can be duplicated; with `Copy` this happens automatically on
//~   assignment.
//~ - `Debug`: can be printed with `{:?}`.
//~ - `PartialEq` and `Eq`: can be compared with `==`.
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
//~ Rust enum variants can hold data. `Stopping(Instant)` carries the time at which to
//~ close the stream. That time exists only while stopping, so there can't be a leftover
//~ timer in any other state. This is how rumber avoids umber's bug where a forgotten
//~ timer shut down new audio.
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
//~ A `struct` groups named fields. `<B>` makes it generic: `B` stands for any backend
//~ type, the real device or the pretend one in tests. The compiler makes a separate
//~ version for each, so the flexibility costs nothing at run time.
pub struct Engine<B> {
    backend: B,
    //~ Ownership is Rust's central idea: every value has exactly one owner, and is freed
    //~ when that owner goes away. There is no garbage collector.
    //~
    //~ `Params` is needed by two threads, so neither can be the only owner. `Arc<T>`
    //~ ("atomically reference counted") solves this: it is a shared handle that counts
    //~ its copies and frees the value when the last one is gone.
    params: Arc<Params>,
    phase: Phase,
}

//~ `impl` holds a type's functions, separately from its fields. `B: AudioBackend` is a
//~ requirement: these exist only when `B` is a type that provides what the `AudioBackend`
//~ trait asks for (see backend.rs).
impl<B: AudioBackend> Engine<B> {
    //~ `Self` is short for the type being implemented, `Engine<B>`.
    //~
    //~ `new` has no `self` parameter, so it is called on the type: `Engine::new(...)`.
    //~ `backend` is passed without `&`, so the engine takes ownership and the caller can
    //~ no longer use it.
    pub fn new(backend: B) -> Self {
        //~ The last expression in a function is its return value, with no `return` and no
        //~ semicolon. `backend,` is short for `backend: backend,`.
        Self {
            backend,
            params: Arc::default(),
            phase: Phase::Stopped,
        }
    }

    //~ A first parameter of `self` makes this a method, called as `engine.params()`.
    //~ - `&self` borrows the engine to read it.
    //~ - `&mut self` borrows it to change it.
    //~ A borrow is temporary access without ownership. Rust allows either many readers or
    //~ a single writer at a time, never both, and checks this when compiling. That rule
    //~ prevents a whole family of bugs, including data races between threads.
    pub fn params(&self) -> &Arc<Params> {
        &self.params
    }

    pub fn state(&self) -> State {
        //~ `match` is an expression: the chosen arm's value becomes the function's return
        //~ value. The `if` after a pattern is a "guard", an extra condition for that arm.
        //~ `Stopping(_)` matches whatever time it holds, ignoring it.
        match self.phase {
            Phase::Stopped => State::Stopped,
            Phase::Running if self.params.fade() < 1.0 => State::FadingIn,
            Phase::Running => State::Playing,
            Phase::Stopping(_) => State::FadingOut,
            Phase::Restarting(_) => State::Restarting,
        }
    }

    /// Starts playback. During a fade-out, turns the same stream back up.
    //~ `|` in a pattern means "or". The important arm is `Stopping`: moving to `Running`
    //~ discards the pending close time, so the old stream simply fades back up. That is
    //~ the equivalent of the first umber fix.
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
    //~ `now` is passed in rather than read from the clock here. That lets tests pretend
    //~ time has passed instead of waiting.
    pub fn stop(&mut self, now: Instant) {
        self.params.set_playing(false);
        match self.phase {
            Phase::Running => self.phase = Phase::Stopping(now + TEARDOWN_DELAY),
            Phase::Restarting(_) => self.phase = Phase::Stopped,
            //~ `{}` is an empty block: nothing to do.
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
            //~ Here the pattern takes the stored time out of the variant and names it
            //~ `at`.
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
    //~ Returns `Some(time)` when there is timed work ahead, and `None` when there isn't.
    pub fn next_deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::Stopping(at) | Phase::Restarting(at) => Some(at),
            Phase::Stopped | Phase::Running => None,
        }
    }

    //~ No `pub`, so only this file can call it.
    //~
    //~ This is the hardest function in the crate, so here it is in steps. The device's
    //~ sample rate isn't known until the backend opens it. So instead of passing a
    //~ finished audio callback, we pass a function that builds one:
    //~ 1. `Arc::clone` makes a second handle to the same `Params` (it doesn't copy the
    //~    settings).
    //~ 2. The outer closure receives the sample rate and creates the audio thread's
    //~    private state.
    //~ 3. It returns the inner closure, which is what the audio thread calls for every
    //~    buffer. That one owns `params` and `state` because of `move`.
    fn start(&mut self) -> Result<(), Error> {
        self.params.set_playing(true);
        let params = Arc::clone(&self.params);
        //~ `Box::new(...)` puts a value on the heap and returns a pointer that owns it.
        //~ It is needed because closures differ in size, and a `Box` always has the same
        //~ size. `|out|` is the inner closure's parameter: the buffer to fill. `&mut
        //~ state` lends `state` to `render` so it can be changed there.
        let result = self.backend.start(Box::new(move |sample_rate| {
            let mut state = RenderState::new(sample_rate, seed());
            Box::new(move |out| assert_no_alloc(|| render(&params, &mut state, out)))
        }));
        //~ `if` is also an expression, so its value can be assigned. If starting failed,
        //~ we go back to `Stopped`. That is the equivalent of the second umber fix: play
        //~ can be tried again.
        self.phase = if result.is_ok() {
            Phase::Running
        } else {
            self.params.set_playing(false);
            Phase::Stopped
        };
        //~ No semicolon, so this is the return value: the caller gets the original
        //~ success or error.
        result
    }

    fn close(&mut self) {
        self.backend.stop();
        self.params.set_fade(0.0);
    }
}

/// Different noise each time; nothing here needs to be unpredictable.
fn seed() -> u64 {
    //~ A seed is the random number generator's starting point; the current time makes it
    //~ different on each run. `duration_since` returns a `Result`, and `map_or(0, f)`
    //~ means "0 if it failed, otherwise `f` of the value". `as u64` converts the number
    //~ to a 64-bit unsigned integer.
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_nanos() as u64)
}
