//! Diskar och nätverksenheter som har en bokstav.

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
    pub bokstav: char,
    /// Diskens namn. Tomt om det saknas eller inte går att läsa.
    pub namn: String,
    pub typ: Enhetstyp,
    /// Volymens serienummer. Saknas för nätverksenheter och tomma läsare.
    pub volym: Option<u32>,
}
