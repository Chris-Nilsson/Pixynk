//! Diskar och nätverksenheter som är anslutna.

pub use crate::system::{delningar, enheter};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enhetstyp {
    Intern,
    Flyttbar,
    Natverk,
    Annan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enhet {
    #[cfg(windows)]
    pub bokstav: char,
    /// Mappen där disken är ansluten.
    #[cfg(not(windows))]
    pub rot: std::path::PathBuf,
    /// Diskens namn. Tomt om det saknas eller inte går att läsa.
    pub namn: String,
    pub typ: Enhetstyp,
    /// Diskens nummer. Saknas i Windows för nätverksenheter och tomma läsare.
    pub volym: Option<u32>,
}
