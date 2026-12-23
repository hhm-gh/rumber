//~ FILE 9 of 11: THE LIST OF NOISE TYPES
//~ The list of noise types and their names.
//~
//~ Main Rust ideas here: a simple enum, and implementing standard traits so that the type
//~ works with printing and parsing.
use core::{fmt, str::FromStr};

//~ `Hash` lets the type be used as a key in a hash map; the others are explained in
//~ engine.rs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoiseType {
    White,
    Pink,
    Brown,
}

impl NoiseType {
    //~ A constant that belongs to the type, used as `NoiseType::ALL`. It is an array of
    //~ three `Self`, meaning `NoiseType`.
    pub const ALL: [Self; 3] = [Self::White, Self::Pink, Self::Brown];

    /// The name saved in settings; the same strings the Swift app persists.
    //~ `const fn` can also be run at compile time. `self` without `&` takes the value
    //~ itself; that's fine because `NoiseType` is `Copy`, so the caller keeps its own.
    //~
    //~ `'static` is a lifetime. Lifetimes say how long a reference stays valid; `'static`
    //~ means for the whole run of the program, true here because the names are built into
    //~ it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::White => "White",
            Self::Pink => "Pink",
            Self::Brown => "Brown",
        }
    }
}

//~ `Display` is the trait behind `{}` in `println!`. (`{:?}` uses `Debug` instead.) The
//~ `'_` in `Formatter<'_>` is a lifetime that the compiler fills in by itself.
impl fmt::Display for NoiseType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        //~ `pad` writes the text and respects width settings such as `{:>6}`.
        f.pad(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
//~ A struct with no fields. The fact that it exists is all the information it carries:
//~ the name wasn't recognised.
pub struct ParseNoiseTypeError;

impl fmt::Display for ParseNoiseTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown noise type")
    }
}

//~ Mark it as a proper error type. The body is empty because the trait's methods all have
//~ default versions.
impl core::error::Error for ParseNoiseTypeError {}

//~ Implementing `FromStr` is what makes `"White".parse()` work for this type. `type Err`
//~ names the error type that goes with it.
impl FromStr for NoiseType {
    type Err = ParseNoiseTypeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        //~ Here `find`'s closure compares the names, `ok_or` turns "not found" into an
        //~ error, and the resulting `Result` is returned directly.
        Self::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or(ParseNoiseTypeError)
    }
}

//~ From here on: tests.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_settings_string() {
        for t in NoiseType::ALL {
            //~ The compiler works out that `parse` must produce a `NoiseType`, because
            //~ the result is compared with `Ok(t)`. Below there is nothing to infer it
            //~ from, so it is spelled out with the turbofish: `parse::<NoiseType>()`.
            assert_eq!(t.as_str().parse(), Ok(t));
        }
    }

    #[test]
    fn rejects_unknown_names() {
        assert_eq!("".parse::<NoiseType>(), Err(ParseNoiseTypeError));
        assert_eq!("white".parse::<NoiseType>(), Err(ParseNoiseTypeError));
    }
}
