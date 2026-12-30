//! Kopierar det som användaren har godkänt, med hjälp av rclone.
//!
//! Tre steg som måste göras i ordning: `kontrollera` planen, `provkor` och
//! `kopiera`. En fil som ersätts flyttas först till papperskorgen.
//!
//! Det enda som raderas för gott är filer i papperskorgen som användaren har
//! valt och bekräftat, och det görs bara i `radera`. Där tas också tomma mappar
//! bort.

mod angra;
mod disk;
mod flytta;
#[cfg(not(windows))]
mod flytta_mac;
mod kontroll;
mod kopiering;
mod korgfiler;
mod logg;
mod papperskorg;
#[cfg(test)]
mod prov;
#[cfg(test)]
mod prov_mappar;
#[cfg(test)]
mod prov_papperskorg;
mod radera;
pub mod rapport;
mod rclone;
mod tillfalle;
mod tomma;

pub use angra::angra;
pub use kontroll::{kontrollera, Forberedd, Granser, Hinder, Villkor};
pub use kopiering::{Framsteg, Provkord};
pub use korgfiler::Orsak;
pub use papperskorg::{flytta_hit, granska_korgar, Korgpost, Papperskorg};
pub use rapport::Rapport;
pub use rclone::Rclone;
pub use tomma::ta_bort_tomma;
