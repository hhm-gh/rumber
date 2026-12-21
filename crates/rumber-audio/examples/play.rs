//! Plays noise through the default output device.
//!
//! ```sh
//! cargo run --release --example play -- brown
//! cargo run --release --example play -- white --volume 0.2 --cutoff 5000 --seconds 3
//! ```
//!
//! Without `--seconds` it plays until you press Enter.

use std::{
    io,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use rumber_audio::{CpalBackend, Engine, Error, NoiseType, State};

/// In debug builds, aborts if the audio callback allocates.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const USAGE: &str =
    "usage: play <white|pink|brown> [--volume 0-1] [--cutoff 100-10000] [--seconds N]";

fn main() -> Result<(), Error> {
    let mut engine = Engine::new(CpalBackend::default());
    let mut seconds = None;
    let mut args = std::env::args().skip(1);
    let name = args.next().ok_or(USAGE)?;
    let noise_type = NoiseType::ALL
        .into_iter()
        .find(|t| t.as_str().eq_ignore_ascii_case(&name))
        .ok_or(USAGE)?;
    engine.params().set_noise_type(noise_type);
    while let Some(option) = args.next() {
        let value: f32 = args.next().ok_or(USAGE)?.parse().map_err(|_| USAGE)?;
        match option.as_str() {
            "--volume" => engine.params().set_volume(value),
            "--cutoff" => engine.params().set_cutoff(value),
            "--seconds" => seconds = Some(Duration::try_from_secs_f32(value)?),
            _ => return Err(USAGE.into()),
        }
    }

    let (send_enter, enter) = mpsc::channel();
    if seconds.is_none() {
        println!("Press Enter to stop.");
        thread::spawn(move || {
            let _ = io::stdin().read_line(&mut String::new());
            let _ = send_enter.send(());
        });
    }

    let begin = Instant::now();
    engine.play()?;
    let mut shown = None;
    loop {
        let now = Instant::now();
        engine.update(now)?;
        let state = engine.state();
        if shown != Some(state) {
            println!("{:>6} ms  {state:?}", begin.elapsed().as_millis());
            shown = Some(state);
        }
        if state == State::Stopped {
            return Ok(());
        }
        if enter.try_recv().is_ok() || seconds.is_some_and(|s| now >= begin + s) {
            engine.stop(now);
        }
        thread::sleep(Duration::from_millis(5));
    }
}
