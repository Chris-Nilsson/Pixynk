//! Påhittade testmappar och simulerade läslager.
//!
//! Skriver bara i en egen mapp under datorns tillfälliga mapp. Används aldrig
//! av appen.

#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use karna::kalla::{Diskkalla, Kalla, Lasfel, Post, Tid, Typ};

/// Två små bilder utan motiv, med olika bilddata.
pub const BILD_1: &[u8] = include_bytes!("../bilder/monster1.jpg");
pub const BILD_2: &[u8] = include_bytes!("../bilder/monster2.jpg");

/// Filmer på två sekunder med samma fyra färger som `tiff_farger`. Den tredje
/// är märkt så att den ska visas vriden ett kvarts varv medurs.
pub const FILM_AVI: &[u8] = include_bytes!("../bilder/film.avi");
pub const FILM_MOV: &[u8] = include_bytes!("../bilder/film.mov");
pub const FILM_STAENDE: &[u8] = include_bytes!("../bilder/film-staende.mov");

/// En färgprofil där rött och grönt har bytt plats.
pub const PROFIL_UTBYTT: &[u8] = include_bytes!("../bilder/utbytt.icc");

/// Sekunder sedan 1970 för tider som testerna använder.
pub const AR_2010: u64 = 1_265_450_400;
pub const AR_2025: u64 = 1_764_410_400;
pub const AR_2084: u64 = 3_628_756_800;

/// Lägger in ett EXIF-block med fotodatum i en JPEG.
pub fn med_fotodatum(jpeg: &[u8], datum: &str) -> Vec<u8> {
    let mut text = datum.as_bytes().to_vec();
    text.push(0);
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    // IFD0 med en pekare till EXIF-delen, som börjar på byte 26.
    tiff.extend([1, 0, 0x69, 0x87, 4, 0, 1, 0, 0, 0, 26, 0, 0, 0, 0, 0, 0, 0]);
    // DateTimeOriginal, med texten på byte 44.
    tiff.extend([1, 0, 0x03, 0x90, 2, 0]);
    tiff.extend((text.len() as u32).to_le_bytes());
    tiff.extend([44, 0, 0, 0, 0, 0, 0, 0]);
    tiff.extend(text);
    let mut ut = jpeg[..2].to_vec();
    ut.extend([0xFF, 0xE1]);
    ut.extend((tiff.len() as u16 + 8).to_be_bytes());
    ut.extend(b"Exif\0\0");
    ut.extend(tiff);
    ut.extend(&jpeg[2..]);
    ut
}

/// En påhittad RAW-fil med samma uppbyggnad som NEF, CR2 och ARW: TIFF med
/// bilddata och ett fotodatum.
pub fn tiff_raw(datum: &str, bilddata: &[u8]) -> Vec<u8> {
    let mut text = datum.as_bytes().to_vec();
    text.push(0);
    let falt = |tagg: u16, typ: u16, antal: usize, varde: usize| {
        let mut rad = tagg.to_le_bytes().to_vec();
        rad.extend(typ.to_le_bytes());
        rad.extend((antal as u32).to_le_bytes());
        rad.extend((varde as u32).to_le_bytes());
        rad
    };
    // IFD0 ligger på byte 8, EXIF-delen efter den och sist texten och bilden.
    let exif = 8 + 2 + 9 * 12 + 4;
    let text_vid = exif + 2 + 12 + 4;
    let bild_vid = text_vid + text.len();
    let mut ut = b"II*\0\x08\0\0\0".to_vec();
    ut.extend([9, 0]);
    for (tagg, typ, varde) in [
        (0x0100, 4, 8),
        (0x0101, 4, 8),
        (0x0102, 3, 8),
        (0x0103, 3, 1),
        (0x0106, 3, 1),
        (0x0111, 4, bild_vid),
        (0x0116, 4, 8),
        (0x0117, 4, bilddata.len()),
        (0x8769, 4, exif),
    ] {
        ut.extend(falt(tagg, typ, 1, varde));
    }
    ut.extend([0; 4]);
    ut.extend([1, 0]);
    ut.extend(falt(0x9003, 2, text.len(), text_vid));
    ut.extend([0; 4]);
    ut.extend(text);
    ut.extend(bilddata);
    ut
}

/// En TIFF på 160 × 120 med rött och grönt överst, och blått och vitt underst.
/// `bitar` är 8 eller 16 per färg.
pub fn tiff_farger(bitar: u16, orientering: u16, profil: &[u8]) -> Vec<u8> {
    const BREDD: u32 = 160;
    const HOJD: u32 = 120;
    let mut punkter = Vec::new();
    for y in 0..HOJD {
        for x in 0..BREDD {
            let farg = match (x < BREDD / 2, y < HOJD / 2) {
                (true, true) => [255, 0, 0],
                (false, true) => [0, 255, 0],
                (true, false) => [0, 0, 255],
                (false, false) => [255; 3],
            };
            for varde in farg {
                punkter.extend(std::iter::repeat_n(varde, usize::from(bitar / 8)));
            }
        }
    }
    let antal = 11 + u32::from(!profil.is_empty());
    let efter = 8 + 2 + antal * 12 + 4;
    let profil_vid = efter + 6;
    let punkter_vid = (profil_vid + profil.len() as u32).next_multiple_of(2);
    let mut falt = vec![
        (0x0100u16, 4u16, 1u32, BREDD),
        (0x0101, 4, 1, HOJD),
        (0x0102, 3, 3, efter),
        (0x0103, 3, 1, 1),
        (0x0106, 3, 1, 2),
        (0x0111, 4, 1, punkter_vid),
        (0x0112, 3, 1, orientering.into()),
        (0x0115, 3, 1, 3),
        (0x0116, 4, 1, HOJD),
        (0x0117, 4, 1, punkter.len() as u32),
        (0x011C, 3, 1, 1),
    ];
    if !profil.is_empty() {
        falt.push((0x8773, 7, profil.len() as u32, profil_vid));
    }
    let mut ut = b"II*\0\x08\0\0\0".to_vec();
    ut.extend((falt.len() as u16).to_le_bytes());
    for (tagg, typ, antal, varde) in falt {
        ut.extend(tagg.to_le_bytes());
        ut.extend(typ.to_le_bytes());
        ut.extend(antal.to_le_bytes());
        ut.extend(varde.to_le_bytes());
    }
    ut.extend([0; 4]);
    for _ in 0..3 {
        ut.extend(bitar.to_le_bytes());
    }
    ut.extend(profil);
    ut.resize(punkter_vid as usize, 0);
    ut.extend(punkter);
    ut
}

/// En påhittad RAW-fil som bara innehåller en inbäddad JPEG.
pub fn raw_med_bild(jpeg: &[u8]) -> Vec<u8> {
    let mut ut = b"II*\0\x08\0\0\0".to_vec();
    // En tom IFD0 som pekar vidare till IFD1, där kameran lägger bilden.
    ut.extend([1, 0]);
    ut.extend([0x03, 0x01, 3, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
    ut.extend(26u32.to_le_bytes());
    ut.extend([2, 0]);
    for (tagg, varde) in [(0x0201u16, 56), (0x0202, jpeg.len() as u32)] {
        ut.extend(tagg.to_le_bytes());
        ut.extend([4, 0, 1, 0, 0, 0]);
        ut.extend(varde.to_le_bytes());
    }
    ut.extend([0; 4]);
    ut.extend(jpeg);
    ut
}

/// En påhittad CRW-fil. `sekunder` är fotodatumet räknat från 1970.
pub fn crw(sekunder: u32, bilddata: &[u8]) -> Vec<u8> {
    let mut ut = b"II\x1a\0\0\0HEAPCCDR".to_vec();
    ut.resize(26, 0);
    let mut tid = sekunder.to_le_bytes().to_vec();
    tid.resize(12, 0);
    ut.extend(&tid);
    ut.extend(bilddata);
    let katalog = (tid.len() + bilddata.len()) as u32;
    ut.extend([2, 0]);
    for (tagg, langd, plats) in [
        (0x180e_u16, tid.len(), 0),
        (0x2005, bilddata.len(), tid.len()),
    ] {
        ut.extend(tagg.to_le_bytes());
        ut.extend((langd as u32).to_le_bytes());
        ut.extend((plats as u32).to_le_bytes());
    }
    ut.extend(katalog.to_le_bytes());
    ut
}

/// Testerna får skriva `\\` mellan delarna, som i Windows.
fn sokvag_i(sokvag: &str) -> PathBuf {
    sokvag.split(['\\', '/']).collect()
}

/// En sökväg som systemet skriver den, från en som är skriven med `\\`.
pub fn nativ(sokvag: &str) -> String {
    sokvag.replace('\\', std::path::MAIN_SEPARATOR_STR)
}

/// En fil som är låst så länge den här finns.
pub struct Last {
    #[cfg(windows)]
    _fil: File,
    #[cfg(unix)]
    plats: PathBuf,
}

#[cfg(unix)]
impl Last {
    fn stall_in(&self, rattighet: u32, flagga: &str) {
        use std::os::unix::fs::PermissionsExt;
        let ratt = || {
            fs::set_permissions(&self.plats, fs::Permissions::from_mode(rattighet)).unwrap();
        };
        let flaggor = || {
            let mut kommando = std::process::Command::new("/usr/bin/chflags");
            assert!(kommando
                .arg(flagga)
                .arg(&self.plats)
                .status()
                .unwrap()
                .success());
        };
        // En låst fil går inte att ändra rättigheter på.
        if flagga == "uchg" {
            ratt();
            flaggor();
        } else {
            flaggor();
            ratt();
        }
    }
}

#[cfg(unix)]
impl Drop for Last {
    fn drop(&mut self) {
        self.stall_in(0o644, "nouchg");
    }
}

/// En tillfällig mapp som tas bort när testet är klart.
pub struct Testmapp {
    rot: PathBuf,
}

/// Allt som testfall 11 kräver ska vara oförändrat: namn, ändringstid och innehåll.
pub type Avbild = BTreeMap<PathBuf, (SystemTime, Vec<u8>)>;

impl Testmapp {
    #[allow(clippy::new_without_default)]
    pub fn ny() -> Self {
        static NUMMER: AtomicU32 = AtomicU32::new(0);
        let nummer = NUMMER.fetch_add(1, Ordering::Relaxed);
        let rot =
            std::env::temp_dir().join(format!("bildsynk-test-{}-{nummer}", std::process::id()));
        // Misslyckas om mappen redan finns, så att inget annat kan skrivas över.
        fs::create_dir(&rot).unwrap();
        Self {
            rot: rot.canonicalize().unwrap(),
        }
    }

    pub fn rot(&self) -> &Path {
        &self.rot
    }

    /// Skapar en fil. `sekunder` är ändringstiden räknad från 1970.
    pub fn skriv(&self, sokvag: &str, data: &[u8], sekunder: u64) -> &Self {
        let mal = self.rot.join(sokvag_i(sokvag));
        fs::create_dir_all(mal.parent().unwrap()).unwrap();
        let mut fil = File::create(&mal).unwrap();
        fil.write_all(data).unwrap();
        // En nätverksmapp på Mac skickar innehållet till servern först senare.
        // Då sätter servern ändringstiden till just då, över den satta tiden.
        karna::till_disken(&fil).unwrap();
        fil.set_modified(UNIX_EPOCH + Duration::from_secs(sekunder))
            .unwrap();
        karna::till_disken(&fil).unwrap();
        self
    }

    /// Håller en fil låst så länge svaret finns, som ett program som har den
    /// öppen.
    pub fn las_fast(&self, sokvag: &str) -> Last {
        let plats = self.rot.join(sokvag_i(sokvag));
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let mut val = File::options();
            Last {
                _fil: val.read(true).share_mode(0).open(plats).unwrap(),
            }
        }
        // Mac låser inte öppna filer. Där får filen i stället varken läsas,
        // ändras eller flyttas.
        #[cfg(unix)]
        {
            let last = Last { plats };
            last.stall_in(0o000, "uchg");
            last
        }
    }

    /// En länk till en annan mapp. Kräver utvecklarläge eller administratör.
    pub fn lank(&self, sokvag: &str, till: &Path) -> std::io::Result<()> {
        #[cfg(unix)]
        use std::os::unix::fs::symlink as lank;
        #[cfg(windows)]
        use std::os::windows::fs::symlink_dir as lank;
        lank(till, self.rot.join(sokvag_i(sokvag)))
    }

    /// Tar bort en tom mapp.
    pub fn ta_bort_mapp(&self, sokvag: &str) {
        fs::remove_dir(self.rot.join(sokvag_i(sokvag))).unwrap();
    }

    pub fn ta_bort(&self, sokvag: &str) {
        fs::remove_file(self.rot.join(sokvag_i(sokvag))).unwrap();
    }

    pub fn mapp(&self, sokvag: &str) -> PathBuf {
        let mapp = self.rot.join(sokvag_i(sokvag));
        fs::create_dir_all(&mapp).unwrap();
        mapp
    }

    pub fn kalla(&self) -> Diskkalla {
        Diskkalla::ny(&self.rot).unwrap()
    }

    pub fn avbild(&self) -> Avbild {
        let mut avbild = Avbild::new();
        let mut kvar = vec![self.rot.clone()];
        while let Some(mapp) = kvar.pop() {
            for post in mapp.read_dir().unwrap() {
                let sokvag = post.unwrap().path();
                let info = sokvag.metadata().unwrap();
                let innehall = if info.is_dir() {
                    kvar.push(sokvag.clone());
                    Vec::new()
                } else {
                    fs::read(&sokvag).unwrap()
                };
                avbild.insert(sokvag, (info.modified().unwrap(), innehall));
            }
        }
        avbild
    }
}

impl Drop for Testmapp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.rot);
    }
}

/// Ett läslager i minnet, för namn som Windows inte kan skapa i samma mapp.
#[derive(Default)]
pub struct Minneskalla {
    filer: BTreeMap<PathBuf, (Vec<u8>, Tid)>,
}

impl Minneskalla {
    #[must_use]
    pub fn med(mut self, sokvag: &str, data: &[u8]) -> Self {
        self.filer
            .insert(sokvag.into(), (data.to_vec(), Tid(Tid::SEKUND)));
        self
    }
}

impl Kalla for Minneskalla {
    fn kontrollera_rot(&self) -> Result<(), Lasfel> {
        Ok(())
    }

    fn lista(&self, mapp: &Path) -> Result<Vec<Post>, Lasfel> {
        let mut poster: BTreeMap<OsString, Typ> = BTreeMap::new();
        for (sokvag, (data, tid)) in &self.filer {
            let Ok(rel) = sokvag.strip_prefix(mapp) else {
                continue;
            };
            let mut delar = rel.iter();
            let Some(namn) = delar.next() else { continue };
            let typ = if delar.next().is_some() {
                Typ::Mapp
            } else {
                Typ::Fil {
                    storlek: data.len() as u64,
                    andrad: *tid,
                    bara_i_molnet: false,
                }
            };
            poster.insert(namn.to_owned(), typ);
        }
        Ok(poster
            .into_iter()
            .map(|(namn, typ)| Post { namn, typ })
            .collect())
    }

    fn oppna(&self, fil: &Path) -> Result<Box<dyn Read + '_>, Lasfel> {
        match self.filer.get(fil) {
            Some((data, _)) => Ok(Box::new(Cursor::new(data))),
            None => Err(Lasfel::ny("Hittades inte", "Not found")),
        }
    }
}

/// Simulerar fel ovanpå ett annat läslager.
pub struct Storning<'a> {
    inre: &'a dyn Kalla,
    /// Sidan försvinner efter så här många läsningar.
    borta_efter: Option<usize>,
    lasningar: AtomicUsize,
    olasliga: BTreeSet<PathBuf>,
}

impl<'a> Storning<'a> {
    pub fn borta_efter(inre: &'a dyn Kalla, lasningar: usize) -> Self {
        Self {
            inre,
            borta_efter: Some(lasningar),
            lasningar: AtomicUsize::new(0),
            olasliga: BTreeSet::new(),
        }
    }

    pub fn olaslig(inre: &'a dyn Kalla, sokvag: &str) -> Self {
        Self {
            inre,
            borta_efter: None,
            lasningar: AtomicUsize::new(0),
            olasliga: BTreeSet::from([sokvag.into()]),
        }
    }

    /// Antal gånger som sidan har lästs.
    pub fn lasningar(&self) -> usize {
        self.lasningar.load(Ordering::Relaxed)
    }

    fn las(&self, sokvag: &Path) -> Result<(), Lasfel> {
        let gjorda = self.lasningar.fetch_add(1, Ordering::Relaxed);
        if self.borta_efter.is_some_and(|max| gjorda >= max) {
            return Err(Lasfel::ny(
                "Enheten är inte ansluten",
                "The drive is not connected",
            ));
        }
        if self.olasliga.contains(sokvag) {
            return Err(Lasfel::ny("Behörighet saknas", "Access denied"));
        }
        Ok(())
    }
}

impl Kalla for Storning<'_> {
    fn kontrollera_rot(&self) -> Result<(), Lasfel> {
        if self.borta_efter.is_some_and(|max| self.lasningar() >= max) {
            return Err(Lasfel::ny(
                "Enheten är inte ansluten",
                "The drive is not connected",
            ));
        }
        self.inre.kontrollera_rot()
    }

    fn lista(&self, mapp: &Path) -> Result<Vec<Post>, Lasfel> {
        self.las(mapp)?;
        self.inre.lista(mapp)
    }

    fn oppna(&self, fil: &Path) -> Result<Box<dyn Read + '_>, Lasfel> {
        self.las(fil)?;
        self.inre.oppna(fil)
    }
}
