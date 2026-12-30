//! Pixynks kärna: läser och jämför mappar.
//!
//! Kärnan läser bara. Funktioner som skriver, flyttar, döper om eller raderar
//! är spärrade i `clippy.toml`, och kontrollen stoppar bygget.

#[cfg(not(windows))]
compile_error!("Kärnan kräver Windows. En annan plattform behöver en egen system.rs.");

pub mod analys;
mod avkodning;
pub mod bild;
pub mod compare;
pub mod datum;
pub mod exiftool;
pub mod filter;
pub mod inspect;
pub mod judge;
pub mod kalla;
pub mod plan;
pub mod scan;
mod system;
pub mod text;
pub mod urval;
pub mod volym;

pub use system::{lokal_tid, visa_i_utforskaren, Vaken};

/// Versionen som visas i appens fönster.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn versionen_har_tre_delar() {
        assert_eq!(VERSION.split('.').count(), 3);
    }
}
