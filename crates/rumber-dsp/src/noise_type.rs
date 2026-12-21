use core::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoiseType {
    White,
    Pink,
    Brown,
}

impl NoiseType {
    pub const ALL: [Self; 3] = [Self::White, Self::Pink, Self::Brown];

    /// The name saved in settings; the same strings the Swift app persists.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::White => "White",
            Self::Pink => "Pink",
            Self::Brown => "Brown",
        }
    }
}

impl fmt::Display for NoiseType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseNoiseTypeError;

impl fmt::Display for ParseNoiseTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown noise type")
    }
}

impl core::error::Error for ParseNoiseTypeError {}

impl FromStr for NoiseType {
    type Err = ParseNoiseTypeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or(ParseNoiseTypeError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_settings_string() {
        for t in NoiseType::ALL {
            assert_eq!(t.as_str().parse(), Ok(t));
        }
    }

    #[test]
    fn rejects_unknown_names() {
        assert_eq!("".parse::<NoiseType>(), Err(ParseNoiseTypeError));
        assert_eq!("white".parse::<NoiseType>(), Err(ParseNoiseTypeError));
    }
}
