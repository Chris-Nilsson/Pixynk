//! Flyttar filer mellan mappar på samma disk. Enda filen som får göra det.
//!
//! En flytt skriver aldrig över något och kopierar aldrig till en annan disk:
//! båda delarna måste begäras särskilt av Windows, och här begärs inget. På Mac
//! gör `flytta_mac.rs` samma sak.
//! `verktyg/kontrollera_skrivskydd.py` vaktar att det förblir så.

#![allow(unsafe_code, clippy::disallowed_methods)]

use std::fs;
use std::io;
use std::path::{Component, Path};

use karna::kalla::{Diskkalla, Typ};
use karna::skriv;
use karna::text::Text;

/// Någon annan har filen öppen: ERROR_SHARING_VIOLATION och
/// ERROR_LOCK_VIOLATION. Mac kan flytta en öppen fil.
const UPPTAGEN: &[i32] = if cfg!(windows) { &[32, 33] } else { &[] };

/// Bara vanliga namn, räknat från en mapp. Inget som leder ut ur den.
pub(crate) fn trygg(sokvag: &Path) -> Result<(), Text> {
    let vanlig = |del: Component| match del {
        Component::Normal(namn) => !namn
            .to_string_lossy()
            .contains(|t: char| matches!(t, ':' | '/' | '\\') || t.is_control()),
        _ => false,
    };
    if sokvag.components().next().is_some() && sokvag.components().all(vanlig) {
        Ok(())
    } else {
        Err(Text::ny(
            "Filens plats går inte att använda",
            "The location of the file cannot be used",
        ))
    }
}

/// Flyttar en fil till en ledig plats på samma disk.
pub(crate) fn fil(
    fran: &Diskkalla,
    sokvag: &Path,
    till: &Diskkalla,
    ny: &Path,
) -> Result<(), Text> {
    trygg(sokvag)?;
    trygg(ny)?;
    if fran.volym() != till.volym() {
        return Err(Text::ny(
            "Filer flyttas bara inom samma disk",
            "Files are only moved within the same drive",
        ));
    }
    let fore = fran.uppgift(sokvag).map_err(|e| e.0)?;
    if !matches!(fore, Some(Typ::Fil { .. })) {
        return Err(Text::ny(
            "Filen finns inte längre",
            "The file no longer exists",
        ));
    }
    mappar(till, ny.parent().unwrap_or(Path::new("")))?;
    if till.uppgift(ny).map_err(|e| e.0)?.is_some() {
        return Err(upptagen());
    }
    let svar = flytta(&fran.plats(sokvag), &till.plats(ny));
    // Tittar efter i stället för att lita på svaret, som kan ha försvunnit på
    // vägen från en NAS.
    let framme = till.uppgift(ny).is_ok_and(|typ| typ == fore);
    let borta = fran.uppgift(sokvag).is_ok_and(|typ| typ.is_none());
    match svar {
        _ if framme && borta => Ok(()),
        Err(fel) => Err(orsak(&fel)),
        Ok(()) => Err(Text::av(|s| {
            skriv!(
                s,
                "Flytten kunde inte bekräftas. Leta efter filen i {}",
                "The move could not be confirmed. Look for the file in {}",
                till.vanlig_sokvag(ny).display()
            )
        })),
    }
}

fn upptagen() -> Text {
    Text::ny(
        "Det finns redan en fil på platsen, så inget har ändrats",
        "There is already a file in that place, so nothing was changed",
    )
}

fn orsak(fel: &io::Error) -> Text {
    if fel.kind() == io::ErrorKind::AlreadyExists {
        return upptagen();
    }
    match fel.raw_os_error() {
        Some(kod) if UPPTAGEN.contains(&kod) => Text::ny(
            "Filen används av ett annat program, så den har inte flyttats",
            "The file is in use by another program, so it was not moved",
        ),
        _ => Text::av(|s| {
            skriv!(
                s,
                "Filen kunde inte flyttas: {fel}",
                "The file could not be moved: {fel}"
            )
        }),
    }
}

/// Skapar mapparna på vägen som saknas. Svarar ja om den innersta är ny. En
/// länk följs aldrig.
pub(crate) fn mappar(i: &Diskkalla, sokvag: &Path) -> Result<bool, Text> {
    let mut ny = false;
    let delar: Vec<_> = sokvag.ancestors().collect();
    for mapp in delar.into_iter().rev().filter(|m| *m != Path::new("")) {
        trygg(mapp)?;
        ny = match i.uppgift(mapp).map_err(|e| e.0)? {
            Some(Typ::Mapp) => false,
            None => {
                fs::create_dir(i.plats(mapp)).map_err(|fel| {
                    Text::av(|s| {
                        skriv!(
                            s,
                            "Mappen {} kunde inte skapas: {fel}",
                            "The folder {} could not be created: {fel}",
                            i.vanlig_sokvag(mapp).display()
                        )
                    })
                })?;
                true
            }
            Some(_) => {
                return Err(Text::av(|s| {
                    skriv!(
                        s,
                        "{} är inte en vanlig mapp",
                        "{} is not an ordinary folder",
                        i.vanlig_sokvag(mapp).display()
                    )
                }))
            }
        };
    }
    Ok(ny)
}

#[cfg(windows)]
fn flytta(fran: &Path, till: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    let bred =
        |sokvag: &Path| -> Vec<u16> { sokvag.as_os_str().encode_wide().chain([0]).collect() };
    let (fran, till) = (bred(fran), bred(till));
    // SAFETY: båda sökvägarna slutar med noll och lever under anropet.
    if unsafe { MoveFileExW(fran.as_ptr(), till.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
use crate::flytta_mac::flytta;
