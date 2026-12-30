//! Raderar för gott, men bara i en papperskorg. Utanför den tas bara tomma
//! mappar bort, och halvfärdiga kopior som rclone lämnade efter sig i samma
//! kopiering. Enda filen som får radera något som inte är programmets eget. `verktyg/kontrollera_skrivskydd.py`
//! vaktar att den inte gör något mer.

#![allow(clippy::disallowed_methods)]

use std::fs;
use std::io;
use std::path::Path;

use karna::filter::ar_korg;
use karna::kalla::{Diskkalla, Kalla, Typ};
use karna::plan::{halvfardig, Filuppgift};
use karna::skriv;
use karna::text::Text;

use crate::flytta::trygg;
use crate::kontroll::ar;
use crate::korgfiler::historikfil;
use crate::tillfalle::ar_tid;

/// Mappen måste vara en papperskorg, och den måste vara samma som förut.
fn kontrollera_korg(korg: &Diskkalla) -> Result<(), Text> {
    let hel = korg.vanlig_sokvag(Path::new(""));
    let namn = hel.file_name().unwrap_or_default().to_string_lossy();
    if !ar_korg(&namn) {
        return Err(Text::ny(
            "Bara filer i papperskorgen får raderas",
            "Only files in the recycle bin may be deleted",
        ));
    }
    korg.kontrollera_rot().map_err(|e| e.0)
}

/// Raderar en fil i papperskorgen, om den ser ut som när den visades.
pub(crate) fn fil(korg: &Diskkalla, sokvag: &Path, vantad: &Filuppgift) -> Result<(), Text> {
    kontrollera_korg(korg)?;
    trygg(sokvag)?;
    // En länk på vägen gör att filen inte känns igen.
    match korg.uppgift(sokvag).map_err(|e| e.0)? {
        Some(typ @ Typ::Fil { .. }) if ar(&typ, vantad) => {}
        Some(_) => {
            return Err(Text::ny(
                "Filen har ändrats sedan den visades, så den har inte raderats",
                "The file has changed since it was shown, so it was not deleted",
            ))
        }
        None => {
            return Err(Text::ny(
                "Filen finns inte längre",
                "The file no longer exists",
            ))
        }
    }
    ta_bort(korg, sokvag).map_err(|fel| {
        Text::av(|s| {
            skriv!(
                s,
                "Filen kunde inte raderas: {fel}",
                "The file could not be deleted: {fel}"
            )
        })
    })
}

/// Raderar en halvfärdig kopia som rclone skapade i den här kopieringen, när
/// användaren har pausat eller stoppat. Bara en vanlig fil med rclones namn
/// för halvfärdiga kopior: `bild.jpg.1a2b3c4d.partial`. Originalet och färdiga
/// kopior har aldrig det namnet.
pub(crate) fn halv_kopia(sida: &Diskkalla, sokvag: &Path) -> Result<(), Text> {
    trygg(sokvag)?;
    let namn = (sokvag.file_name()).and_then(|namn| namn.to_str());
    if namn.and_then(halvfardig).is_none() {
        return Err(Text::ny(
            "Bara halvfärdiga kopior får raderas",
            "Only unfinished copies may be deleted",
        ));
    }
    match sida.uppgift(sokvag).map_err(|e| e.0)? {
        Some(Typ::Fil { .. }) => ta_bort(sida, sokvag).map_err(|fel| {
            Text::av(|s| {
                skriv!(
                    s,
                    "Den halvfärdiga kopian kunde inte raderas: {fel}",
                    "The unfinished copy could not be deleted: {fel}"
                )
            })
        }),
        Some(_) => Err(Text::ny(
            "Det är inte en vanlig fil, så den har inte raderats",
            "It is not a regular file, so it was not deleted",
        )),
        None => Ok(()),
    }
}

fn ta_bort(korg: &Diskkalla, sokvag: &Path) -> io::Result<()> {
    fs::remove_file(korg.plats(sokvag))
}

/// Tar bort en mapp, om den är tom och inte är en länk.
pub(crate) fn tom_mapp(korg: &Diskkalla, mapp: &Path) -> bool {
    // Windows nekar om något finns kvar i mappen.
    trygg(mapp).is_ok()
        && korg.uppgift(mapp) == Ok(Some(Typ::Mapp))
        && korg.lista(mapp).is_ok_and(|poster| poster.is_empty())
        && fs::remove_dir(korg.plats(mapp)).is_ok()
}

/// Tar bort mappar som en ångrad kopiering skapade på `sida`, den innersta
/// först. Finns något kvar i en mapp får den vara, även om det är dolt.
pub(crate) fn stada_nya(sida: &Diskkalla, mappar: &[&Path]) {
    let mut mappar = mappar.to_vec();
    mappar.sort_by_key(|mapp| std::cmp::Reverse(mapp.components().count()));
    for mapp in mappar {
        tom_mapp(sida, mapp);
    }
}

/// Städar när filen på `sokvag` har lämnat papperskorgen: mapparna som den låg
/// i, så länge de är tomma, och historiken när det sista från den tiden är
/// borta. Papperskorgen själv blir kvar. Går det inte att städa gör det inget.
pub(crate) fn stada(korg: &Diskkalla, sokvag: &Path) {
    if kontrollera_korg(korg).is_err() || trygg(sokvag).is_err() {
        return;
    }
    let mut tom = None;
    for mapp in (sokvag.ancestors().skip(1)).filter(|m| *m != Path::new("")) {
        if !tom_mapp(korg, mapp) {
            return;
        }
        tom = mapp.to_str();
    }
    if let Some(tid) = tom.filter(|tid| ar_tid(tid)) {
        let historik = historikfil(tid);
        if matches!(korg.uppgift(&historik), Ok(Some(Typ::Fil { .. }))) {
            let _ = ta_bort(korg, &historik);
        }
    }
}
