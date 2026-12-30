//! Alla direkta anrop till Windows. Enda filen som får innehålla `unsafe`.
//!
//! `CreateFileW` används med åtkomst 0, som varken ger rätt att läsa eller
//! ändra innehållet, och på ett ställe med rätt att bara läsa.

#![allow(unsafe_code)]

use std::ffi::OsString;
use std::fs::{File, Metadata};
use std::io;
use std::marker::PhantomData;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::FromRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, FILETIME, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME,
};
use windows_sys::Win32::Globalization::{
    GetUserDefaultUILanguage, NormalizationC, NormalizeString,
};
use windows_sys::Win32::NetworkManagement::NetManagement::NetApiBufferFree;
use windows_sys::Win32::Security::Cryptography::{
    BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData, BCRYPT_HASH_HANDLE,
    BCRYPT_SHA256_ALG_HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetFileInformationByHandle, GetLogicalDrives,
    GetVolumeInformationW, NetShareEnum, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_NO_BUFFERING, FILE_FLAG_SEQUENTIAL_SCAN, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, SHARE_INFO_1, STYPE_DISKTREE, STYPE_TEMPORARY,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};
use windows_sys::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows_sys::Win32::UI::Shell::{ILFree, SHOpenFolderAndSelectItems, SHParseDisplayName};

use crate::datum::Tidpunkt;
use crate::kalla::{Tid, Typ};
use crate::volym::{Enhet, Enhetstyp};

const INGEN_ATKOMST: u32 = 0;

/// Felen när en disk inte kan läsas förbi minnet: ERROR_NOT_SUPPORTED och
/// ERROR_INVALID_PARAMETER.
pub const STODS_INTE: [i32; 2] = [50, 87];

/// Filen finns bara i molnet och skulle laddas ner om den öppnades.
const BARA_I_MOLNET: u32 = 0x0040_0000 | 0x0004_0000 | 0x0000_1000;

pub fn typ_av(info: &Metadata) -> Typ {
    if info.file_type().is_symlink() {
        Typ::Lank
    } else if info.is_dir() {
        Typ::Mapp
    } else {
        Typ::Fil {
            storlek: info.file_size(),
            andrad: Tid(info.last_write_time()),
            bara_i_molnet: info.file_attributes() & BARA_I_MOLNET != 0,
        }
    }
}

/// När filen ändrades och skapades.
pub fn tider(info: &Metadata) -> [Tid; 2] {
    [Tid(info.last_write_time()), Tid(info.creation_time())]
}

/// Sökvägen i den form som Utforskaren förstår, utan `\\?\`.
pub fn vanlig_sokvag(sokvag: &Path) -> PathBuf {
    let delar: Vec<u16> = sokvag.as_os_str().encode_wide().collect();
    let utan = |inledning: &str| {
        let inledning: Vec<u16> = inledning.encode_utf16().collect();
        delar.strip_prefix(&inledning[..]).map(OsString::from_wide)
    };
    if let Some(rest) = utan(r"\\?\UNC\") {
        let mut natverk = OsString::from(r"\\");
        natverk.push(rest);
        return natverk.into();
    }
    utan(r"\\?\").map_or_else(|| sokvag.to_owned(), PathBuf::from)
}

/// SHA-256, beräknad av Windows.
pub struct Sha256(BCRYPT_HASH_HANDLE);

impl Sha256 {
    pub fn ny() -> io::Result<Self> {
        let mut handtag = null_mut();
        // SAFETY: utparametern är giltig. Windows sköter hashobjektets minne
        // när bufferten är null.
        let status = unsafe {
            BCryptCreateHash(
                BCRYPT_SHA256_ALG_HANDLE,
                &mut handtag,
                null_mut(),
                0,
                null(),
                0,
                0,
            )
        };
        kontrollera(status)?;
        Ok(Self(handtag))
    }

    pub fn mata(&mut self, data: &[u8]) -> io::Result<()> {
        for del in data.chunks(1 << 30) {
            // SAFETY: pekaren och längden beskriver `del`, som bara läses.
            kontrollera(unsafe { BCryptHashData(self.0, del.as_ptr(), del.len() as u32, 0) })?;
        }
        Ok(())
    }

    pub fn klar(self) -> io::Result<[u8; 32]> {
        let mut summa = [0; 32];
        // SAFETY: SHA-256 är 32 byte, lika lång som bufferten.
        kontrollera(unsafe { BCryptFinishHash(self.0, summa.as_mut_ptr(), 32, 0) })?;
        Ok(summa)
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        // SAFETY: handtaget skapades i `ny` och frigörs bara här.
        unsafe { BCryptDestroyHash(self.0) };
    }
}

fn kontrollera(status: i32) -> io::Result<()> {
    if status < 0 {
        return Err(io::Error::other(format!(
            "Windows kunde inte beräkna kontrollsumman (0x{status:08X})"
        )));
    }
    Ok(())
}

/// Om Windows visas på svenska för användaren.
pub fn pa_svenska() -> bool {
    // SAFETY: tar inga argument och kan inte misslyckas.
    let sprak = unsafe { GetUserDefaultUILanguage() };
    // Huvudspråket ligger i de tio lägsta bitarna. 0x1D är svenska.
    sprak & 0x3FF == 0x1D
}

/// Namnet som mappen visar det. Windows ändrar inte formen.
pub fn filnamn(namn: OsString) -> OsString {
    namn
}

/// Väntar tills det som skrivits har nått disken.
pub fn till_disken(fil: &File) -> io::Result<()> {
    fil.sync_all()
}

/// Gör om text till NFC, så att å, ä och ö alltid skrivs på samma sätt.
/// Ger `None` om texten inte är giltig.
pub fn nfc(text: &str) -> Option<String> {
    if text.is_ascii() {
        return Some(text.to_owned());
    }
    let kalla: Vec<u16> = text.encode_utf16().collect();
    let langd = i32::try_from(kalla.len()).ok()?;
    // NFC är aldrig längre än tre gånger källan i UTF-16.
    let mut mal = vec![0u16; kalla.len() * 3];
    // SAFETY: båda pekarna och längderna beskriver giltiga buffertar.
    let skrivet = unsafe {
        NormalizeString(
            NormalizationC,
            kalla.as_ptr(),
            langd,
            mal.as_mut_ptr(),
            mal.len() as i32,
        )
    };
    let skrivet = usize::try_from(skrivet).ok().filter(|&n| n > 0)?;
    String::from_utf16(mal.get(..skrivet)?).ok()
}

/// Pekar ut en mapp på en viss disk, oavsett hur sökvägen skrivs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identitet {
    pub(crate) volym: u32,
    fil: u64,
}

/// Öppnar något som redan finns.
fn oppna(sokvag: &Path, atkomst: u32, flaggor: u32) -> io::Result<HANDLE> {
    let bred: Vec<u16> = sokvag.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `bred` slutar med noll och lever under anropet.
    let handtag = unsafe {
        CreateFileW(
            bred.as_ptr(),
            atkomst,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            flaggor,
            null_mut(),
        )
    };
    if handtag == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(handtag)
}

/// Öppnar en fil för läsning förbi Windows minne, så att det som läses
/// verkligen kommer från disken eller nätverket.
pub fn oppna_forbi_minnet(fil: &Path) -> io::Result<File> {
    let handtag = oppna(
        fil,
        GENERIC_READ,
        FILE_FLAG_NO_BUFFERING | FILE_FLAG_SEQUENTIAL_SCAN,
    )?;
    // SAFETY: handtaget är öppet och ägs bara av filen, som stänger det.
    Ok(unsafe { File::from_raw_handle(handtag) })
}

pub fn identitet(sokvag: &Path) -> io::Result<Identitet> {
    let handtag = oppna(sokvag, INGEN_ATKOMST, FILE_FLAG_BACKUP_SEMANTICS)?;
    // SAFETY: strukturen består av heltal, där noll är ett giltigt värde.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: handtaget är giltigt och `info` går att skriva till.
    let lyckades = unsafe { GetFileInformationByHandle(handtag, &mut info) };
    let fel = io::Error::last_os_error();
    // SAFETY: handtaget är öppet och stängs bara här.
    unsafe { CloseHandle(handtag) };
    if lyckades == 0 {
        return Err(fel);
    }
    Ok(Identitet {
        volym: info.dwVolumeSerialNumber,
        fil: u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
    })
}

/// Ledigt utrymme i byte på disken där `mapp` ligger.
pub fn ledigt(mapp: &Path) -> io::Result<u64> {
    // Windows kräver ett avslutande snedstreck för en nätverksmapp.
    let mapp = mapp.join("");
    let bred: Vec<u16> = mapp.as_os_str().encode_wide().chain([0]).collect();
    let mut ledigt = 0;
    // SAFETY: `bred` slutar med noll och `ledigt` går att skriva till. De
    // andra uppgifterna behövs inte och får vara null.
    let lyckades =
        unsafe { GetDiskFreeSpaceExW(bred.as_ptr(), &mut ledigt, null_mut(), null_mut()) };
    if lyckades == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(ledigt)
}

/// Tiden på klockan i datorns tidszon, med rätt sommartid för den dagen.
pub fn lokal_tid(tid: Tid) -> Option<Tidpunkt> {
    let filtid = FILETIME {
        dwLowDateTime: tid.0 as u32,
        dwHighDateTime: (tid.0 >> 32) as u32,
    };
    // SAFETY: strukturen består av heltal, där noll är ett giltigt värde.
    let (mut utc, mut lokal): (SYSTEMTIME, SYSTEMTIME) = unsafe { std::mem::zeroed() };
    // SAFETY: alla pekare gäller lokala strukturer. Null står för datorns tidszon.
    let lyckades = unsafe {
        FileTimeToSystemTime(&filtid, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(null(), &utc, &mut lokal) != 0
    };
    lyckades.then_some(Tidpunkt {
        ar: lokal.wYear,
        manad: lokal.wMonth as u8,
        dag: lokal.wDay as u8,
        timme: lokal.wHour as u8,
        minut: lokal.wMinute as u8,
        sekund: lokal.wSecond as u8,
    })
}

/// Öppnar mappen i Utforskaren med filen markerad. Filen öppnas inte.
pub fn visa_i_utforskaren(fil: &Path) -> io::Result<()> {
    let bred: Vec<u16> = fil.as_os_str().encode_wide().chain([0]).collect();
    // Utforskaren kräver COM, som måste startas och stoppas på samma tråd.
    std::thread::scope(|trad| trad.spawn(|| visa_bred(&bred)).join())
        .unwrap_or_else(|_| Err(io::Error::other("Utforskaren svarade inte")))
}

fn visa_bred(sokvag: &[u16]) -> io::Result<()> {
    assert_eq!(sokvag.last(), Some(&0));
    let resultat = |kod: i32| {
        if kod < 0 {
            return Err(io::Error::from_raw_os_error(kod));
        }
        Ok(())
    };
    // SAFETY: tråden är ny och har inte startat COM tidigare.
    resultat(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) })?;
    let mut plats = null_mut();
    // SAFETY: `sokvag` slutar med noll och `plats` går att skriva till.
    let mut svar = resultat(unsafe {
        SHParseDisplayName(sokvag.as_ptr(), null_mut(), &mut plats, 0, null_mut())
    });
    if svar.is_ok() {
        // SAFETY: `plats` är giltig efter anropet ovan. Utan lista markeras
        // själva platsen i mappen den ligger i.
        svar = resultat(unsafe { SHOpenFolderAndSelectItems(plats, 0, null(), 0) });
        // SAFETY: `plats` ägs av oss och frigörs bara här.
        unsafe { ILFree(plats) };
    }
    // SAFETY: hör ihop med CoInitializeEx ovan, på samma tråd.
    unsafe { CoUninitialize() };
    svar
}

/// Hindrar datorn från att gå i vila medan den finns. Skärmen får slockna.
/// Gäller tråden som skapade den, och kan därför inte flyttas till en annan.
pub struct Vaken(PhantomData<*const ()>);

impl Vaken {
    pub fn ny() -> Self {
        // SAFETY: anropet tar bara ett tal. Går det inte kan datorn somna,
        // men jämförelsen blir inte fel.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Self(PhantomData)
    }
}

impl Drop for Vaken {
    fn drop(&mut self) {
        // SAFETY: samma tråd som i `ny`, och åter till det vanliga.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

/// Alla enheter som har en bokstav just nu.
pub fn enheter() -> Vec<Enhet> {
    // SAFETY: anropet har inga parametrar.
    let finns = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(nummer, _)| finns & (1 << nummer) != 0)
        .map(|(_, bokstav)| enhet(bokstav))
        .collect()
}

fn enhet(bokstav: char) -> Enhet {
    let rot: Vec<u16> = format!("{bokstav}:\\\0").encode_utf16().collect();
    // SAFETY: `rot` slutar med noll och lever under anropet.
    let typ = match unsafe { GetDriveTypeW(rot.as_ptr()) } {
        2 => Enhetstyp::Flyttbar,
        3 => Enhetstyp::Intern,
        4 => Enhetstyp::Natverk,
        _ => Enhetstyp::Annan,
    };
    // En nätverksenhet som inte svarar skulle hålla upp hela listan.
    let (namn, volym) = if typ == Enhetstyp::Natverk {
        (String::new(), None)
    } else {
        volymuppgifter(&rot).unwrap_or_default()
    };
    Enhet {
        bokstav,
        namn,
        typ,
        volym,
    }
}

/// Diskens namn och serienummer. `rot` slutar med noll.
fn volymuppgifter(rot: &[u16]) -> Option<(String, Option<u32>)> {
    assert_eq!(rot.last(), Some(&0));
    let mut namn = [0u16; 261];
    let mut volym = 0;
    let mut lage = 0;
    // SAFETY: `rot` slutar med noll, och buffertarna och längden är giltiga.
    // Felläget gäller bara den här tråden och hindrar Windows från att visa
    // en ruta när en kortläsare är tom.
    let lyckades = unsafe {
        SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut lage);
        let lyckades = GetVolumeInformationW(
            rot.as_ptr(),
            namn.as_mut_ptr(),
            namn.len() as u32,
            &mut volym,
            null_mut(),
            null_mut(),
            null_mut(),
            0,
        );
        SetThreadErrorMode(lage, null_mut());
        lyckades
    };
    if lyckades == 0 {
        return None;
    }
    let slut = namn.iter().position(|&t| t == 0).unwrap_or(namn.len());
    Some((String::from_utf16_lossy(&namn[..slut]), Some(volym)))
}

/// Namnen på mapparna som en NAS eller en annan dator delar ut. Dolda
/// delningar och skrivare tas inte med. Frågan ändrar inget på servern.
pub fn delningar(server: &str) -> io::Result<Vec<String>> {
    let server: Vec<u16> = format!(r"\\{server}").encode_utf16().chain([0]).collect();
    let mut lista = null_mut();
    let (mut lasta, mut finns) = (0, 0);
    // SAFETY: `server` slutar med noll och utparametrarna går att skriva till.
    // Alla delningar får plats i ett svar, så det behövs ingen fortsättning.
    let status = unsafe {
        NetShareEnum(
            server.as_ptr(),
            1,
            &mut lista,
            u32::MAX,
            &mut lasta,
            &mut finns,
            null_mut(),
        )
    };
    if status != 0 || lista.is_null() {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    // SAFETY: Windows har fyllt listan med `lasta` poster av den här sorten,
    // rätt placerade i minnet, och den finns kvar tills den frigörs nedan.
    let poster =
        unsafe { std::slice::from_raw_parts(lista.cast::<SHARE_INFO_1>(), lasta as usize) };
    let mut namn: Vec<String> = poster
        .iter()
        .filter(|post| post.shi1_type & !STYPE_TEMPORARY == STYPE_DISKTREE)
        // SAFETY: namnet är en text som slutar med noll, i samma lista.
        .map(|post| unsafe { text(post.shi1_netname) })
        .filter(|namn| !namn.is_empty() && !namn.ends_with('$'))
        .collect();
    // SAFETY: listan kommer från NetShareEnum och frigörs bara här.
    unsafe { NetApiBufferFree(lista.cast()) };
    namn.sort_by_key(|namn| namn.to_lowercase());
    Ok(namn)
}

/// # Safety
/// `plats` måste vara null eller peka på en text som slutar med noll.
unsafe fn text(plats: *const u16) -> String {
    if plats.is_null() {
        return String::new();
    }
    let langd = (0..).take_while(|&i| *plats.add(i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(plats, langd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_stammer_med_kant_varde() {
        let mut sha = Sha256::ny().unwrap();
        sha.mata(b"a").unwrap();
        sha.mata(b"bc").unwrap();
        let text: String = sha
            .klar()
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            text,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn nfc_forenar_a_med_ring() {
        assert_eq!(nfc("a\u{30a}r").as_deref(), Some("\u{e5}r"));
        assert_eq!(nfc("\u{e5}r").as_deref(), Some("\u{e5}r"));
        assert_eq!(nfc("").as_deref(), Some(""));
    }

    #[test]
    fn tiden_visas_i_datorns_tidszon() {
        // 2010-02-06 10:00:00 UTC. Ingen tidszon är mer än 14 timmar bort.
        let tid = lokal_tid(Tid((1_265_450_400 + 11_644_473_600) * Tid::SEKUND)).unwrap();
        assert_eq!((tid.ar, tid.manad, tid.sekund), (2010, 2, 0));
        assert!((5..=7).contains(&tid.dag));
        assert_eq!(lokal_tid(Tid(u64::MAX)), None);
    }

    #[test]
    fn utforskaren_oppnas_inte_for_en_fil_som_saknas() {
        assert!(visa_i_utforskaren(Path::new(r"C:\finns inte\bild.jpg")).is_err());
    }

    #[test]
    fn enheten_med_windows_finns() {
        let enheter = enheter();
        let c = enheter.iter().find(|e| e.bokstav == 'C').unwrap();
        assert!(c.volym.is_some());
    }
}
