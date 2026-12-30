//! Papperskorgens egna filer: historiken, och ikonen som syns i Utforskaren.
//! Skriver bara nya filer, aldrig över en som finns.

#![allow(unsafe_code, clippy::disallowed_methods)]

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use karna::kalla::Diskkalla;
use serde::{Deserialize, Serialize};

/// Mappen för historiken, i papperskorgen.
pub(crate) const HISTORIK: &str = "Historik";
const INSTALLNING: &str = "desktop.ini";
const IKON: &str = "Pixynk.ico";
/// Ikonen i papperskorgar från tiden före version 1.0.
const GAMMAL_IKON: &str = "Bildsynk.ico";
#[cfg(windows)]
const IKONEN: &[u8] = include_bytes!("papperskorg.ico");
#[cfg(windows)]
const TEXT: &str = "[.ShellClassInfo]\r\n\
    IconResource=Pixynk.ico,0\r\n\
    InfoTip=Filer som Pixynk har flyttat hit. Återställ eller radera dem i appen. \
    / Files that Pixynk has moved here. Restore or delete them in the app.\r\n";

/// Räcker till ungefär en miljon filer.
const MAX_STORLEK: u64 = 600 << 20;

/// Papperskorgens egna filer visas inte som något användaren har slängt.
pub(crate) fn ar_egen(sokvag: &Path) -> bool {
    [INSTALLNING, IKON, GAMMAL_IKON]
        .iter()
        .any(|namn| sokvag == Path::new(namn))
        || sokvag.starts_with(HISTORIK)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orsak {
    /// Användaren valde filen.
    Vald,
    Ersatt,
    /// Filen var raderad på den andra sidan, och ett schema följde efter.
    Raderad,
    Angrad,
    /// Filen byttes mot en äldre version ur papperskorgen.
    Bytt,
    /// En kopia som avbröts mitt i.
    Halv,
    /// En kopia som inte stämde med originalet. Filen kopierades en gång till.
    Felaktig,
    /// Någon annan har lagt dit filen.
    Okand,
}

/// Var en fil i papperskorgen låg förut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ursprung {
    pub rot: String,
    pub sokvag: String,
    pub orsak: Orsak,
}

pub(crate) fn historikfil(tid: &str) -> PathBuf {
    Path::new(HISTORIK).join(format!("{tid}.jsonl"))
}

/// Skrivs innan filerna flyttas. `HISTORIK` måste finnas.
pub(crate) fn skriv_historik<'a>(
    korg: &Diskkalla,
    tid: &str,
    rader: impl IntoIterator<Item = &'a Ursprung>,
) -> io::Result<()> {
    let mut text = Vec::new();
    for rad in rader {
        serde_json::to_writer(&mut text, rad)?;
        text.push(b'\n');
    }
    let mut fil = File::create_new(korg.plats(&historikfil(tid)))?;
    fil.write_all(&text)?;
    karna::till_disken(&fil)
}

/// Ursprunget för filerna som flyttades vid en viss tid. Tomt om historiken
/// saknas eller inte går att läsa.
pub(crate) fn las_historik(korg: &Diskkalla, tid: &str) -> HashMap<String, Ursprung> {
    let mut text = Vec::new();
    if let Ok(fil) = File::open(korg.plats(&historikfil(tid))) {
        let _ = fil.take(MAX_STORLEK).read_to_end(&mut text);
    }
    text.split(|&byte| byte == b'\n')
        .map_while(|rad| serde_json::from_slice::<Ursprung>(rad).ok())
        .map(|rad| (rad.sokvag.clone(), rad))
        .collect()
}

/// Ger en ny papperskorg en ikon och en förklaring. Går det inte fungerar den
/// ändå, till exempel på en NAS där Windows inte visar dem.
#[cfg(windows)]
pub(crate) fn mark(korg: &Diskkalla) {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
    };

    let skriv = |namn: &str, data: &[u8]| -> io::Result<()> {
        let plats = korg.plats(Path::new(namn));
        File::create_new(&plats)?.write_all(data)?;
        attribut(&plats, FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)
    };
    let text: Vec<u8> = "\u{FEFF}"
        .encode_utf16()
        .chain(TEXT.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    let _ = skriv(IKON, IKONEN)
        .and_then(|()| skriv(INSTALLNING, &text))
        // Säger till Utforskaren att läsa desktop.ini. Det går fortfarande att
        // lägga filer i mappen.
        .and_then(|()| attribut(&korg.plats(Path::new("")), FILE_ATTRIBUTE_READONLY));
}

/// Finder läser inte desktop.ini, och där skulle filerna synas.
#[cfg(not(windows))]
pub(crate) fn mark(_korg: &Diskkalla) {}

#[cfg(windows)]
fn attribut(sokvag: &Path, attribut: u32) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::SetFileAttributesW;

    let bred: Vec<u16> = sokvag.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `bred` slutar med noll och lever under anropet.
    if unsafe { SetFileAttributesW(bred.as_ptr(), attribut) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
