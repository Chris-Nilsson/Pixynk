//! Alla direkta anrop till macOS utom avkodningen. Motsvarar `system.rs` och
//! läser bara: inget här kan skriva, flytta eller radera.

#![allow(unsafe_code)]

use std::ffi::{c_char, c_void, CStr, CString, OsString};
use std::fs::{File, Metadata};
use std::io;
use std::marker::PhantomData;
use std::os::fd::AsRawFd;
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

use crate::datum::Tidpunkt;
use crate::kalla::{namnnyckel, Tid, Typ};
use crate::volym::{Enhet, Enhetstyp};

pub type Cf = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub fn CFRelease(objekt: Cf);
    fn CFStringCreateWithBytes(
        minne: Cf,
        byte: *const u8,
        langd: isize,
        kodning: u32,
        markt: u8,
    ) -> Cf;
    fn CFStringCreateMutableCopy(minne: Cf, hogst: isize, text: Cf) -> Cf;
    fn CFStringNormalize(text: Cf, form: isize);
    fn CFStringGetLength(text: Cf) -> isize;
    fn CFStringGetCharacters(text: Cf, del: CFRange, ut: *mut u16);
    fn CFLocaleCopyPreferredLanguages() -> Cf;
    fn CFArrayGetCount(lista: Cf) -> isize;
    fn CFArrayGetValueAtIndex(lista: Cf, nummer: isize) -> Cf;
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(typ: Cf, niva: u32, namn: Cf, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}

extern "C" {
    fn CC_SHA256_Init(lage: *mut ShaLage) -> i32;
    fn CC_SHA256_Update(lage: *mut ShaLage, data: *const c_void, langd: u32) -> i32;
    fn CC_SHA256_Final(ut: *mut u8, lage: *mut ShaLage) -> i32;
}

#[repr(C)]
struct CFRange {
    plats: isize,
    langd: isize,
}

const UTF8: u32 = 0x0800_0100;
const NFC: isize = 2;

/// Ett objekt som släpps när det inte behövs längre.
pub struct Agd(pub Cf);

impl Agd {
    /// Tar över ett objekt som anropet har skapat. `None` om det är null.
    ///
    /// # Safety
    /// Objektet får inte släppas av någon annan.
    pub unsafe fn ny(objekt: Cf) -> Option<Self> {
        (!objekt.is_null()).then(|| Self(objekt))
    }
}

impl Drop for Agd {
    fn drop(&mut self) {
        // SAFETY: objektet är inte null och släpps bara här.
        unsafe { CFRelease(self.0) };
    }
}

fn cf_text(text: &str) -> Option<Agd> {
    // SAFETY: pekaren och längden beskriver `text`, som kopieras.
    unsafe {
        Agd::ny(CFStringCreateWithBytes(
            null(),
            text.as_ptr(),
            text.len() as isize,
            UTF8,
            0,
        ))
    }
}

/// # Safety
/// `text` måste vara en CFString.
unsafe fn rust_text(text: Cf) -> Option<String> {
    let langd = CFStringGetLength(text);
    let mut tecken = vec![0u16; usize::try_from(langd).ok()?];
    CFStringGetCharacters(text, CFRange { plats: 0, langd }, tecken.as_mut_ptr());
    String::from_utf16(&tecken).ok()
}

/// Samma uppbyggnad som CC_SHA256_CTX.
#[repr(C)]
struct ShaLage([u32; 26]);

/// SHA-256, beräknad av macOS.
pub struct Sha256(ShaLage);

impl Sha256 {
    pub fn ny() -> io::Result<Self> {
        let mut lage = ShaLage([0; 26]);
        // SAFETY: `lage` har rätt storlek och går att skriva till.
        unsafe { CC_SHA256_Init(&mut lage) };
        Ok(Self(lage))
    }

    pub fn mata(&mut self, data: &[u8]) -> io::Result<()> {
        for del in data.chunks(1 << 30) {
            // SAFETY: pekaren och längden beskriver `del`, som bara läses.
            unsafe { CC_SHA256_Update(&mut self.0, del.as_ptr().cast(), del.len() as u32) };
        }
        Ok(())
    }

    pub fn klar(mut self) -> io::Result<[u8; 32]> {
        let mut summa = [0; 32];
        // SAFETY: SHA-256 är 32 byte, lika lång som bufferten.
        unsafe { CC_SHA256_Final(summa.as_mut_ptr(), &mut self.0) };
        Ok(summa)
    }
}

/// Om macOS visas på svenska för användaren.
pub fn pa_svenska() -> bool {
    // SAFETY: listan ägs av oss, och texten används bara medan den finns.
    let forsta = unsafe {
        Agd::ny(CFLocaleCopyPreferredLanguages())
            .filter(|lista| CFArrayGetCount(lista.0) > 0)
            .and_then(|lista| rust_text(CFArrayGetValueAtIndex(lista.0, 0)))
    };
    forsta.is_some_and(|sprak| sprak == "sv" || sprak.starts_with("sv-"))
}

/// Gör om text till NFC, så att å, ä och ö alltid skrivs på samma sätt.
pub fn nfc(text: &str) -> Option<String> {
    if text.is_ascii() {
        return Some(text.to_owned());
    }
    let text = cf_text(text)?;
    // SAFETY: kopian ägs av oss och går att ändra.
    unsafe {
        let kopia = Agd::ny(CFStringCreateMutableCopy(null(), 0, text.0))?;
        CFStringNormalize(kopia.0, NFC);
        rust_text(kopia.0)
    }
}

/// Namnet som mappen visar det, i NFC. macOS delar upp å, ä och ö på exFAT och
/// nätverksmappar men inte på Mac-diskar, och hittar filen med båda formerna.
pub fn filnamn(namn: OsString) -> OsString {
    match namn.to_str().and_then(nfc) {
        Some(text) => text.into(),
        None => namn,
    }
}

/// Väntar tills det som skrivits har nått disken. En nätverksmapp har inte den
/// starkaste formen. Där får servern i stället besked om att spara.
pub fn till_disken(fil: &File) -> io::Result<()> {
    match fil.sync_all() {
        Err(fel) if (fel.raw_os_error()).is_some_and(|kod| STODS_INTE.contains(&kod)) => {
            // SAFETY: filen är öppen.
            match unsafe { libc::fsync(fil.as_raw_fd()) } {
                0 => Ok(()),
                _ => Err(io::Error::last_os_error()),
            }
        }
        svar => svar,
    }
}

/// Felen när en disk inte kan läsas förbi minnet.
pub const STODS_INTE: [i32; 3] = [libc::ENOTSUP, libc::EINVAL, libc::ENOTTY];

/// Sekunder mellan år 1601 och 1970.
const TILL_1970: i64 = 11_644_473_600;

/// Filen finns bara i molnet och skulle laddas ner om den öppnades.
const SF_DATALESS: u32 = 0x4000_0000;

pub fn typ_av(info: &Metadata) -> Typ {
    let sort = info.file_type();
    if sort.is_dir() {
        Typ::Mapp
    } else if sort.is_file() {
        Typ::Fil {
            storlek: info.len(),
            andrad: tid(info.mtime(), info.mtime_nsec()),
            bara_i_molnet: info.st_flags() & SF_DATALESS != 0,
        }
    } else {
        // Även rör och enheter, där en läsning kan vänta för alltid.
        Typ::Lank
    }
}

/// Före år 1601 räknas som år 1601.
fn tid(sekunder: i64, nano: i64) -> Tid {
    let sekunder = u64::try_from(sekunder + TILL_1970).unwrap_or(0);
    Tid(sekunder * Tid::SEKUND + nano as u64 / 100)
}

/// När filen ändrades och skapades.
pub fn tider(info: &Metadata) -> [Tid; 2] {
    [
        tid(info.mtime(), info.mtime_nsec()),
        tid(info.st_birthtime(), info.st_birthtime_nsec()),
    ]
}

pub fn vanlig_sokvag(sokvag: &Path) -> PathBuf {
    sokvag.to_owned()
}

/// Pekar ut en mapp på en viss disk, oavsett hur sökvägen skrivs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identitet {
    pub(crate) volym: u32,
    fil: u64,
}

pub fn identitet(sokvag: &Path) -> io::Result<Identitet> {
    let fs = filsystem(sokvag)?;
    let nummer = sokvag.metadata()?.ino();
    let fil = if fs.f_flags & libc::MNT_LOCAL as u32 != 0 {
        nummer
    } else {
        // En nätverksmapp ger samma mapp olika nummer beroende på om å, ä och
        // ö skrivs hela eller uppdelade. Där känns mappen igen på sin plats i
        // delningen, i den form som används för att para ihop namn.
        let rot = falt(&fs.f_mntonname);
        let rot = Path::new(std::ffi::OsStr::from_bytes(&rot));
        let mut sha = Sha256::ny()?;
        let delar = sokvag.components().map(|del| namnnyckel(del.as_os_str()));
        for del in delar.skip(rot.components().count()) {
            sha.mata(del.as_bytes())?;
            sha.mata(b"/")?;
        }
        let summa = sha.klar()?;
        u64::from_be_bytes(summa[..8].try_into().unwrap_or_default())
    };
    Ok(Identitet {
        volym: volymnummer(&fs),
        fil,
    })
}

/// Öppnar en fil för läsning förbi datorns minne, så att det som läses
/// verkligen kommer från disken eller nätverket.
pub fn oppna_forbi_minnet(sokvag: &Path) -> io::Result<File> {
    let fil = File::open(sokvag)?;
    // SAFETY: filen är öppen. F_NOCACHE ändrar bara hur den läses.
    if unsafe { libc::fcntl(fil.as_raw_fd(), libc::F_NOCACHE, 1) } == -1 {
        return Err(io::Error::last_os_error());
    }
    slapp_ur_minnet(&fil)?;
    Ok(fil)
}

/// F_NOCACHE läser ändå det som redan finns i minnet, till exempel en kopia
/// som nyss har skrivits. Därför släpps det först. MS_SYNC gör att det som
/// eventuellt inte har nått disken skrivs dit innan, och aldrig går förlorat.
fn slapp_ur_minnet(fil: &File) -> io::Result<()> {
    let Ok(langd @ 1..) = usize::try_from(fil.metadata()?.len()) else {
        return Ok(());
    };
    // SAFETY: filen är öppen, och ytan läses aldrig och släpps direkt.
    unsafe {
        let yta = libc::mmap(
            null_mut(),
            langd,
            libc::PROT_READ,
            libc::MAP_SHARED,
            fil.as_raw_fd(),
            0,
        );
        // En del nätverk kan inte läsas så här. Då gäller bara F_NOCACHE.
        if yta != libc::MAP_FAILED {
            libc::msync(yta, langd, libc::MS_SYNC | libc::MS_INVALIDATE);
            libc::munmap(yta, langd);
        }
    }
    Ok(())
}

fn filsystem(sokvag: &Path) -> io::Result<libc::statfs> {
    let sokvag = CString::new(sokvag.as_os_str().as_bytes())?;
    // SAFETY: strukturen består av heltal, där noll är ett giltigt värde.
    let mut info: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: `sokvag` slutar med noll och `info` går att skriva till.
    if unsafe { libc::statfs(sokvag.as_ptr(), &mut info) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

fn falt(text: &[c_char]) -> Vec<u8> {
    text.iter()
        .take_while(|&&t| t != 0)
        .map(|&t| t as u8)
        .collect()
}

/// Ett nummer som är detsamma nästa gång disken ansluts. En disk känns igen
/// på sitt UUID, och en nätverksmapp på server och delning.
fn volymnummer(fs: &libc::statfs) -> u32 {
    let markning = volym_uuid(&fs.f_mntonname)
        .map(Vec::from)
        .unwrap_or_else(|| {
            let fran = String::from_utf8_lossy(&falt(&fs.f_mntfromname)).to_lowercase();
            match fran.strip_prefix("//") {
                // Användarnamnet hör inte till platsen.
                Some(plats) => plats.rsplit('@').next().unwrap_or(plats).into(),
                None => fran.into(),
            }
        });
    let summa = Sha256::ny().and_then(|mut sha| {
        sha.mata(&markning)?;
        sha.klar()
    });
    summa.map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn volym_uuid(ansluten: &[c_char]) -> Option<[u8; 16]> {
    #[repr(C, packed(4))]
    struct Svar {
        langd: u32,
        uuid: [u8; 16],
    }
    // SAFETY: strukturen består av heltal, där noll är ett giltigt värde.
    let mut fraga: libc::attrlist = unsafe { std::mem::zeroed() };
    fraga.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    fraga.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
    let mut svar = Svar {
        langd: 0,
        uuid: [0; 16],
    };
    // SAFETY: `ansluten` kommer från statfs och slutar med noll. Svaret får
    // plats i `svar`, vars storlek anges.
    let status = unsafe {
        libc::getattrlist(
            ansluten.as_ptr(),
            (&raw mut fraga).cast(),
            (&raw mut svar).cast(),
            size_of::<Svar>(),
            0,
        )
    };
    let uuid = svar.uuid;
    (status == 0 && svar.langd as usize == size_of::<Svar>() && uuid != [0; 16]).then_some(uuid)
}

/// Ledigt utrymme i byte på disken där `mapp` ligger.
pub fn ledigt(mapp: &Path) -> io::Result<u64> {
    let fs = filsystem(mapp)?;
    Ok(fs.f_bavail * u64::from(fs.f_bsize))
}

/// Tiden på klockan i datorns tidszon, med rätt sommartid för den dagen.
pub fn lokal_tid(tid: Tid) -> Option<Tidpunkt> {
    let sedan_1601 = i64::try_from(tid.0).ok()?;
    let sekunder: libc::time_t = sedan_1601 / Tid::SEKUND as i64 - TILL_1970;
    // SAFETY: strukturen består av heltal och en pekare, som får vara noll.
    let mut lokal: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: båda pekarna gäller lokala värden.
    if unsafe { libc::localtime_r(&sekunder, &mut lokal) }.is_null() {
        return None;
    }
    Some(Tidpunkt {
        ar: u16::try_from(lokal.tm_year + 1900).ok()?,
        manad: lokal.tm_mon as u8 + 1,
        dag: lokal.tm_mday as u8,
        timme: lokal.tm_hour as u8,
        minut: lokal.tm_min as u8,
        sekund: lokal.tm_sec as u8,
    })
}

/// Öppnar mappen i Finder med filen markerad. Filen öppnas inte.
pub fn visa_i_utforskaren(fil: &Path) -> io::Result<()> {
    fil.symlink_metadata()?;
    let fel = || io::Error::other("Finder svarade inte");
    autoreleasepool(|_| {
        let url = fil_url(fil).ok_or_else(fel)?;
        // SAFETY: klasserna och metoderna finns i AppKit, med de här typerna.
        unsafe {
            let lista: Retained<AnyObject> = msg_send![class!(NSArray), arrayWithObject: &*url];
            let finder: Retained<AnyObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
            let _: () = msg_send![&finder, activateFileViewerSelectingURLs: &*lista];
        }
        Ok(())
    })
}

/// En NSURL till en fil som finns.
pub fn fil_url(fil: &Path) -> Option<Retained<AnyObject>> {
    let fil = CString::new(fil.as_os_str().as_bytes()).ok()?;
    let ingen: Option<&AnyObject> = None;
    // SAFETY: `fil` slutar med noll, och metoden finns i Foundation.
    unsafe {
        msg_send![
            class!(NSURL),
            fileURLWithFileSystemRepresentation: fil.as_ptr(),
            isDirectory: false,
            relativeToURL: ingen
        ]
    }
}

/// Hindrar datorn från att gå i vila medan den finns. Skärmen får slockna.
pub struct Vaken(Option<u32>, PhantomData<*const ()>);

impl Vaken {
    pub fn ny() -> Self {
        const PA: u32 = 255;
        let mut id = 0;
        let klart = cf_text("PreventUserIdleSystemSleep")
            .zip(cf_text("Pixynk"))
            // SAFETY: texterna lever under anropet och `id` går att skriva till.
            // Går det inte kan datorn somna, men jämförelsen blir inte fel.
            .is_some_and(|(typ, namn)| unsafe {
                IOPMAssertionCreateWithName(typ.0, PA, namn.0, &mut id) == 0
            });
        Self(klart.then_some(id), PhantomData)
    }
}

impl Drop for Vaken {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            // SAFETY: numret kommer från `ny` och släpps bara här.
            unsafe { IOPMAssertionRelease(id) };
        }
    }
}

/// Startdisken och allt som är anslutet i /Volumes, utom det som macOS döljer.
pub fn enheter() -> Vec<Enhet> {
    anslutna().iter().filter_map(enhet).collect()
}

/// Om platsen ligger på en annan dator eller en NAS. Avgörs av var den är
/// ansluten, utan att något öppnas. Samma namn med andra stora och små
/// bokstäver är samma plats. `None` om sökvägen inte är hel.
pub fn pa_natverket(sokvag: &Path) -> Option<bool> {
    let delar = |plats: &Path| -> Vec<String> {
        plats
            .components()
            .map(|del| namnnyckel(del.as_os_str()))
            .collect()
    };
    let hela = delar(sokvag);
    anslutna()
        .iter()
        .map(|fs| {
            let rot = falt(&fs.f_mntonname);
            (
                delar(Path::new(std::ffi::OsStr::from_bytes(&rot))),
                fs.f_flags,
            )
        })
        .filter(|(rot, _)| hela.starts_with(rot))
        .max_by_key(|(rot, _)| rot.len())
        .map(|(_, flaggor)| flaggor & libc::MNT_LOCAL as u32 == 0)
}

fn anslutna() -> Vec<libc::statfs> {
    // SAFETY: med null svarar anropet bara med antalet.
    let antal = unsafe { libc::getfsstat(null_mut(), 0, libc::MNT_NOWAIT) };
    // Plats för några till, om en disk ansluts emellan.
    let mut alla = Vec::<libc::statfs>::with_capacity(usize::try_from(antal).unwrap_or(0) + 8);
    let storlek = alla.capacity() * size_of::<libc::statfs>();
    // SAFETY: bufferten har den angivna storleken. MNT_NOWAIT frågar inte en
    // server som inte svarar.
    let antal = unsafe { libc::getfsstat(alla.as_mut_ptr(), storlek as i32, libc::MNT_NOWAIT) };
    // SAFETY: anropet har fyllt så många poster.
    unsafe { alla.set_len(usize::try_from(antal).unwrap_or(0)) };
    alla
}

fn enhet(fs: &libc::statfs) -> Option<Enhet> {
    let rot = PathBuf::from(String::from_utf8(falt(&fs.f_mntonname)).ok()?);
    let start = rot == Path::new("/");
    if !start && (!rot.starts_with("/Volumes") || fs.f_flags & libc::MNT_DONTBROWSE as u32 != 0) {
        return None;
    }
    let lokal = fs.f_flags & libc::MNT_LOCAL as u32 != 0;
    let namn = match rot.file_name() {
        Some(namn) => namn.to_string_lossy().into_owned(),
        None => String::new(),
    };
    Some(Enhet {
        namn,
        typ: match (start, lokal) {
            (true, _) => Enhetstyp::Intern,
            (_, true) => Enhetstyp::Flyttbar,
            _ => Enhetstyp::Natverk,
        },
        volym: Some(volymnummer(fs)),
        rot,
    })
}

/// macOS har inget öppet sätt att fråga en server om dess delade mappar.
/// Mapparna ansluts i Finder och syns sedan bland enheterna.
pub fn delningar(_server: &str) -> io::Result<Vec<String>> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Var en öppen fil ligger.
pub fn sokvag_till(fil: &File) -> Option<PathBuf> {
    let mut plats = [0u8; libc::PATH_MAX as usize];
    // SAFETY: filen är öppen, och F_GETPATH skriver högst PATH_MAX byte.
    if unsafe { libc::fcntl(fil.as_raw_fd(), libc::F_GETPATH, plats.as_mut_ptr()) } == -1 {
        return None;
    }
    let plats = CStr::from_bytes_until_nul(&plats).ok()?;
    Some(std::ffi::OsStr::from_bytes(plats.to_bytes()).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kalla::{Diskkalla, Kalla};

    #[test]
    fn sha256_stammer_med_kant_varde() {
        let mut sha = Sha256::ny().unwrap();
        sha.mata(b"a").unwrap();
        sha.mata(b"bc").unwrap();
        let summa = sha.klar().unwrap();
        assert_eq!(summa[..4], [0xBA, 0x78, 0x16, 0xBF]);
        assert_eq!(summa[28..], [0xF2, 0x00, 0x15, 0xAD]);
    }

    #[test]
    fn en_mapp_visar_namnen_i_samma_form() {
        let mapp = testdata::Testmapp::ny();
        mapp.skriv("a\u{30a}a\u{308}.jpg", b"x", testdata::AR_2010);
        let kalla = Diskkalla::ny(mapp.rot()).unwrap();
        let poster = kalla.lista(Path::new("")).unwrap();
        assert_eq!(poster[0].namn, "\u{e5}\u{e4}.jpg");
        assert!(kalla.oppna(Path::new(&poster[0].namn)).is_ok());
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
    fn finder_oppnas_inte_for_en_fil_som_saknas() {
        assert!(visa_i_utforskaren(Path::new("/finns inte/bild.jpg")).is_err());
    }

    #[test]
    fn startdisken_finns_och_kanns_igen() {
        let enheter = enheter();
        let start = enheter.iter().find(|e| e.rot == Path::new("/")).unwrap();
        assert_eq!(start.typ, Enhetstyp::Intern);
        assert_eq!(start.volym, Some(identitet(Path::new("/")).unwrap().volym));
        assert!(volym_uuid(&filsystem(Path::new("/")).unwrap().f_mntonname).is_some());
    }

    #[test]
    fn datorn_halls_vaken() {
        assert!(Vaken::ny().0.is_some());
        pa_svenska();
    }

    /// Hur många av filens sidor som ligger i minnet, av hur många.
    fn i_minnet(fil: &File) -> (usize, usize) {
        let langd = fil.metadata().unwrap().len() as usize;
        // SAFETY: filen är öppen, och listan har plats för alla sidor.
        unsafe {
            let sida = libc::sysconf(libc::_SC_PAGESIZE) as usize;
            let mut sidor = vec![0; langd.div_ceil(sida)];
            let yta = libc::mmap(
                null_mut(),
                langd,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fil.as_raw_fd(),
                0,
            );
            assert_ne!(yta, libc::MAP_FAILED);
            assert_eq!(libc::mincore(yta, langd, sidor.as_mut_ptr()), 0);
            libc::munmap(yta, langd);
            let finns = sidor.iter().filter(|&&s| s & 1 != 0).count();
            (finns, sidor.len())
        }
    }

    #[test]
    fn en_nyss_skriven_fil_lases_fran_disken() {
        let mapp = testdata::Testmapp::ny();
        let data: Vec<u8> = (0..4_000_000u32)
            .map(|i| ((i.wrapping_mul(7919)) >> 5) as u8)
            .collect();
        for nr in 0..20 {
            let namn = format!("{nr}.bin");
            mapp.skriv(&namn, &data, testdata::AR_2010);
            let plats = mapp.rot().join(&namn);
            let (fore, alla) = i_minnet(&File::open(&plats).unwrap());
            let fil = oppna_forbi_minnet(&plats).unwrap();
            let (efter, _) = i_minnet(&fil);
            // En nätverksmapp behåller inte alltid det som skrevs.
            let lokal = pa_natverket(&plats) == Some(false);
            assert!(
                (fore == alla || !lokal) && efter == 0,
                "{fore} och {efter} av {alla}"
            );
            // Inget av det som nyss skrevs har gått förlorat.
            assert!(std::fs::read(&plats).unwrap() == data);
        }
    }
}
