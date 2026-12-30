//! Flytten på Mac. Används bara av `flytta.rs`, som kontrollerar före och
//! efter.
//!
//! En vanlig flytt på Mac skriver över det som ligger på platsen. macOS kan
//! låta bli, men inte på exFAT och nätverksmappar. Där tas platsen först med
//! en ny tom fil, vilket bara går om platsen är ledig, och flytten ersätter
//! den. Ingen annan fil kan då ersättas.
//! `verktyg/kontrollera_skrivskydd.py` vaktar att det förblir så.

#![allow(unsafe_code, clippy::disallowed_methods)]

use std::ffi::CString;
use std::fs::{self, File};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub(crate) fn flytta(fran: &Path, till: &Path) -> io::Result<()> {
    match utan_att_ersatta(fran, till) {
        Err(fel) if matches!(fel.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) => {
            med_tagen_plats(fran, till)
        }
        svar => svar,
    }
}

fn utan_att_ersatta(fran: &Path, till: &Path) -> io::Result<()> {
    let fran = CString::new(fran.as_os_str().as_bytes())?;
    let till = CString::new(till.as_os_str().as_bytes())?;
    // SAFETY: båda sökvägarna slutar med noll och lever under anropet.
    if unsafe { libc::renamex_np(fran.as_ptr(), till.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(crate) fn med_tagen_plats(fran: &Path, till: &Path) -> io::Result<()> {
    drop(File::create_new(till)?);
    // Någon kan ha hunnit skriva i den tomma filen. Då är den inte vår längre.
    if !ar_tom(till) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let svar = fs::rename(fran, till);
    // Kom svaret inte fram kan flytten ändå vara gjord. Är originalet kvar är
    // den tomma filen vår, och den tas bort.
    if svar.is_err() && fran.symlink_metadata().is_ok() && ar_tom(till) {
        let _ = fs::remove_file(till);
    }
    svar
}

fn ar_tom(plats: &Path) -> bool {
    plats
        .symlink_metadata()
        .is_ok_and(|info| info.is_file() && info.len() == 0)
}
