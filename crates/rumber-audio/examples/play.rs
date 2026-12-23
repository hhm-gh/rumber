//~ FILE 1 of 11: THE PLAYER
//~ Reads your options, starts the engine, and checks it every 5 ms until you press Enter.
//~
//~ About these notes: every line starting with `//~` is a Rust tutorial note, not part of
//~ the original code. The files are numbered in reading order, and each idea is explained
//~ where it first appears. The other comment styles you will see:
//~ - `//` is an ordinary comment.
//~ - `///` documents the item just below it.
//~ - `//!` documents the whole file. Rust can build web pages from these two.
//! Plays noise through the default output device.
//!
//! ```sh
//! cargo run --release --example play -- brown
//! cargo run --release --example play -- white --volume 0.2 --cutoff 5000 --seconds 3
//! ```
//!
//! Without `--seconds` it plays until you press Enter.

//~ `use` brings names into this file so they can be written without their full path. `::`
//~ separates the parts of a path, like `/` in a folder path. The braces import several
//~ names at once: `std::io`, `std::sync::mpsc` and so on. `std` is Rust's standard
//~ library.
use std::{
    io,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

//~ `rumber_audio` is our own library (a "crate", Rust's word for a package). The folder
//~ is `rumber-audio`, but names in code can't contain `-`, so it becomes `_`.
use rumber_audio::{CpalBackend, Engine, Error, NoiseType, State};

//~ `#[...]` is an attribute: an instruction to the compiler about the next item.
//~ `#[cfg(debug_assertions)]` means "only compile this in debug builds", so with
//~ `--release` the item below doesn't exist. `#[global_allocator]` makes it the program's
//~ memory allocator. `static` is a single value that exists for the whole run of the
//~ program.
/// In debug builds, aborts if the audio callback allocates.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

//~ `const` is a fixed value known at compile time. Types come after a colon: `USAGE` has
//~ type `&str`, a reference to some text. Constants are written in CAPITALS by
//~ convention.
const USAGE: &str =
    "usage: play <white|pink|brown> [--volume 0-1] [--cutoff 100-10000] [--seconds N]";

//~ `fn` declares a function, and `->` gives its return type.
//~
//~ Rust has no exceptions. A function that can fail returns a `Result<T, E>`: either
//~ `Ok(value)` or `Err(error)`. The success type here is `()`, called "unit", which means
//~ "nothing useful". So main returns either `Ok(())` or an error, which Rust prints
//~ before exiting.
fn main() -> Result<(), Error> {
    //~ `let` creates a variable. Variables can't be changed unless you add `mut`
    //~ (mutable). The type is usually left out, because the compiler works it out.
    //~ `Engine::new(...)` calls a function that belongs to the type `Engine`. `new` is
    //~ just the usual name for a constructor, not a keyword.
    let mut engine = Engine::new(CpalBackend::default());
    //~ Rust has no null. A value that may be missing has type `Option<T>`: either
    //~ `Some(value)` or `None`.
    let mut seconds = None;
    //~ The command-line arguments, as an iterator: something that hands out one item at a
    //~ time. `skip(1)` drops the first, which is the program's own name.
    let mut args = std::env::args().skip(1);
    //~ `next()` returns an `Option`: the next argument, or `None` if there are no more.
    //~ `ok_or(USAGE)` turns that into a `Result`, with `USAGE` as the error.
    //~
    //~ The `?` at the end is everywhere in Rust. It means: if this is `Ok`, give me the
    //~ value inside; if it is an `Err`, return that error from this function now.
    let name = args.next().ok_or(USAGE)?;
    //~ A chain of iterator steps: go through all noise types and find the first whose
    //~ name matches. `|t| ...` is a closure, a small unnamed function; `t` is its
    //~ parameter. `&name` lends `name` to the function instead of giving it away (this is
    //~ called borrowing; more in engine.rs).
    let noise_type = NoiseType::ALL
        .into_iter()
        .find(|t| t.as_str().eq_ignore_ascii_case(&name))
        .ok_or(USAGE)?;
    engine.params().set_noise_type(noise_type);
    //~ `while let` loops as long as the pattern matches: as long as there is another
    //~ argument, put it in `option` and run the body.
    while let Some(option) = args.next() {
        //~ Read the next argument and turn it from text into a number. `f32` is a 32-bit
        //~ floating-point number. `parse()` uses this declared type to know what to
        //~ produce. `map_err(|_| USAGE)` replaces parse's error with our usage text; `_`
        //~ means "a parameter I don't need".
        let value: f32 = args.next().ok_or(USAGE)?.parse().map_err(|_| USAGE)?;
        //~ `match` compares a value with several patterns and runs the first that fits,
        //~ like `switch` elsewhere. The compiler insists that every case is covered. The
        //~ last arm, `_`, means "anything else". `.into()` converts the text to the
        //~ `Error` type.
        match option.as_str() {
            "--volume" => engine.params().set_volume(value),
            "--cutoff" => engine.params().set_cutoff(value),
            "--seconds" => seconds = Some(Duration::try_from_secs_f32(value)?),
            _ => return Err(USAGE.into()),
        }
    }

    //~ A channel carries messages between threads. `channel()` returns two values
    //~ together (a "tuple"), the sending end and the receiving end, and `let (a, b)`
    //~ unpacks them.
    let (send_enter, enter) = mpsc::channel();
    if seconds.is_none() {
        //~ The `!` means `println!` is a macro: code that writes code at compile time.
        //~ You call it much like a function.
        println!("Press Enter to stop.");
        //~ Start a second thread that waits for Enter, so the main loop never has to.
        //~ `move` hands the closure ownership of what it uses (`send_enter`), because the
        //~ thread may outlive this block. `|| { ... }` is a closure with no parameters.
        thread::spawn(move || {
            //~ `let _ =` means "I am ignoring this result on purpose". Without it the
            //~ compiler warns about an unchecked `Result`.
            let _ = io::stdin().read_line(&mut String::new());
            let _ = send_enter.send(());
        });
    }

    let begin = Instant::now();
    engine.play()?;
    let mut shown = None;
    //~ `loop` repeats forever, until a `return` or `break`.
    loop {
        let now = Instant::now();
        engine.update(now)?;
        let state = engine.state();
        //~ Print the state only when it changes.
        if shown != Some(state) {
            //~ `{}` is a placeholder. `{:>6}` right-aligns the first argument in 6
            //~ characters. `{state:?}` prints the variable `state` in its debug form,
            //~ which for an enum is its name.
            println!("{:>6} ms  {state:?}", begin.elapsed().as_millis());
            shown = Some(state);
        }
        if state == State::Stopped {
            return Ok(());
        }
        //~ `try_recv()` checks for a message without waiting. `is_some_and` is true if
        //~ there is a value in `seconds` and the closure's test holds for it. `||`
        //~ between two conditions means "or".
        if enter.try_recv().is_ok() || seconds.is_some_and(|s| now >= begin + s) {
            engine.stop(now);
        }
        thread::sleep(Duration::from_millis(5));
    }
}
