//! Diskar och nätverksenheter som är anslutna.

use std::path::PathBuf;

#[cfg(not(windows))]
pub use crate::system::pa_natverket;
pub use crate::system::{delningar, enheter, tider};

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
    pub rot: PathBuf,
    /// Diskens namn. Tomt om det saknas eller inte går att läsa.
    pub namn: String,
    pub typ: Enhetstyp,
    /// Diskens nummer. Saknas i Windows för nätverksenheter och tomma läsare.
    pub volym: Option<u32>,
}

impl Enhet {
    /// Som användaren känner igen disken: `D:`, eller `/Volumes/Foton`.
    pub fn disk(&self) -> String {
        #[cfg(windows)]
        return format!("{}:", self.bokstav);
        #[cfg(not(windows))]
        self.rot.display().to_string()
    }

    /// Mappen överst på disken.
    pub fn rot(&self) -> PathBuf {
        #[cfg(windows)]
        return format!("{}:\\", self.bokstav).into();
        #[cfg(not(windows))]
        self.rot.clone()
    }
}
