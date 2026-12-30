//! Pixynks kärna: läser och jämför mappar.
//!
//! Kärnan läser bara. Funktioner som skriver, flyttar, döper om eller raderar
//! är spärrade i `clippy.toml`, och kontrollen stoppar bygget.

#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("En ny plattform behöver en egen system.rs och avkodning.rs.");

pub mod analys;
#[cfg_attr(target_os = "macos", path = "avkodning_mac.rs")]
mod avkodning;
pub mod bild;
mod bmp;
pub mod compare;
pub mod datum;
pub mod exiftool;
pub mod filter;
pub mod inspect;
pub mod judge;
pub mod kalla;
pub mod plan;
pub mod scan;
#[cfg_attr(target_os = "macos", path = "system_mac.rs")]
mod system;
pub mod text;
pub mod urval;
pub mod volym;

pub use system::{filnamn, lokal_tid, till_disken, visa_i_utforskaren, Vaken};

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
