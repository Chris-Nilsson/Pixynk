//! Läslagret: enda vägen till filerna som jämförs, och den kan bara läsa.

use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::system::{self, Identitet};
use crate::text::Text;

/// Filen finns bara i molnet och skulle laddas ner om den öppnades.
const BARA_I_MOLNET: u32 = 0x0040_0000 | 0x0004_0000 | 0x0000_1000;

/// En tidpunkt i Windows format: steg om 100 nanosekunder sedan år 1601.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tid(pub u64);

impl Tid {
    pub const SEKUND: u64 = 10_000_000;

    pub fn skillnad(self, annan: Self) -> u64 {
        self.0.abs_diff(annan.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typ {
    Fil {
        storlek: u64,
        andrad: Tid,
        bara_i_molnet: bool,
    },
    Mapp,
    /// En länk till en annan plats. Den följs aldrig.
    Lank,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    pub namn: OsString,
    pub typ: Typ,
}

/// Varför något inte gick att läsa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lasfel(pub Text);

impl Lasfel {
    pub fn ny(sv: &str, en: &str) -> Self {
        Self(Text::ny(sv, en))
    }
}

impl From<io::Error> for Lasfel {
    fn from(fel: io::Error) -> Self {
        Self(match fel.kind() {
            io::ErrorKind::PermissionDenied => Text::ny("Behörighet saknas", "Access denied"),
            io::ErrorKind::NotFound => Text::ny("Hittades inte", "Not found"),
            _ => Text::lika(&fel.to_string()),
        })
    }
}

/// En sida i jämförelsen. Sökvägar anges relativt sidans rot.
pub trait Kalla: Sync {
    /// Ger fel om hela sidan är borta, till exempel en frånkopplad disk.
    fn kontrollera_rot(&self) -> Result<(), Lasfel>;
    fn lista(&self, mapp: &Path) -> Result<Vec<Post>, Lasfel>;
    fn oppna(&self, fil: &Path) -> Result<Box<dyn Read + '_>, Lasfel>;
}

/// En mapp på en disk eller en nätverksenhet.
#[derive(Clone, Debug)]
pub struct Diskkalla {
    rot: PathBuf,
    identitet: Identitet,
}

/// Hur två valda mappar förhåller sig till varandra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlapp {
    Inget,
    SammaMapp,
    /// Den ena mappen ligger inuti den andra.
    Inuti,
}

impl Diskkalla {
    pub fn ny(rot: &Path) -> Result<Self, Lasfel> {
        // Formen \\?\ klarar långa sökvägar och namn som slutar med punkt.
        let rot = rot.canonicalize()?;
        if !rot.is_dir() {
            return Err(Lasfel::ny(
                "Sökvägen är inte en mapp",
                "The path is not a folder",
            ));
        }
        let identitet = system::identitet(&rot)?;
        Ok(Self { rot, identitet })
    }

    /// Jämför diskarnas identitet, så att `Z:\` och `\\server\delning`
    /// känns igen som samma plats.
    pub fn overlapp(&self, annan: &Self) -> Overlapp {
        if self.identitet == annan.identitet {
            Overlapp::SammaMapp
        } else if self.ligger_i(annan) || annan.ligger_i(self) {
            Overlapp::Inuti
        } else {
            Overlapp::Inget
        }
    }

    /// Sökvägen i den form som Utforskaren förstår, utan `\\?\`.
    pub fn vanlig_sokvag(&self, fil: &Path) -> PathBuf {
        let sokvag = self.rot.join(fil);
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
        utan(r"\\?\").map_or_else(|| sokvag.clone(), PathBuf::from)
    }

    /// Hela sökvägen, i formen som klarar långa namn.
    pub fn plats(&self, fil: &Path) -> PathBuf {
        self.rot.join(fil)
    }

    /// Öppnar en fil som kan läsas från valfri plats, men aldrig ändras.
    pub(crate) fn oppna_fil(&self, fil: &Path) -> Result<File, Lasfel> {
        Ok(File::open(self.rot.join(fil))?)
    }

    /// Öppnar en fil som läses förbi Windows minne, om disken klarar det.
    pub fn oppna_forbi_minnet(&self, fil: &Path) -> Result<impl Read, Lasfel> {
        let plats = self.rot.join(fil);
        let (fil, forbi) = match system::oppna_forbi_minnet(&plats) {
            Ok(fil) => (fil, true),
            Err(fel) if stods_inte(&fel) => (File::open(&plats)?, false),
            Err(fel) => return Err(fel.into()),
        };
        Ok(Diskfil {
            fil,
            forbi,
            plats,
            minne: vec![0; BLOCK + JAMN],
            last: 0,
            oanvant: 0..0,
            slut: false,
        })
    }

    /// Ledigt utrymme på disken, i byte, för den som är inloggad.
    pub fn ledigt(&self) -> Result<u64, Lasfel> {
        Ok(system::ledigt(&self.rot)?)
    }

    /// Vad som finns på en plats just nu. `None` om platsen är tom. En länk
    /// någonstans på vägen ger `Typ::Lank`, så att den aldrig följs.
    pub fn uppgift(&self, sokvag: &Path) -> Result<Option<Typ>, Lasfel> {
        let mut plats = self.rot.clone();
        let mut typ = Typ::Mapp;
        for del in sokvag {
            if typ != Typ::Mapp {
                return Err(Lasfel::ny(
                    "En del av sökvägen är inte en mapp",
                    "Part of the path is not a folder",
                ));
            }
            plats.push(del);
            typ = match plats.symlink_metadata() {
                Ok(info) => typ_av(&info),
                Err(fel) if fel.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(fel) => return Err(fel.into()),
            };
            if typ == Typ::Lank {
                break;
            }
        }
        Ok(Some(typ))
    }

    /// Diskens serienummer.
    pub fn volym(&self) -> u32 {
        self.identitet.volym
    }

    /// Om `annan` är samma mapp eller ligger någonstans i den här.
    pub fn innehaller(&self, annan: &Self) -> bool {
        self.identitet == annan.identitet || annan.ligger_i(self)
    }

    fn ligger_i(&self, annan: &Self) -> bool {
        self.rot
            .ancestors()
            .skip(1)
            .any(|mapp| system::identitet(mapp).is_ok_and(|i| i == annan.identitet))
    }
}

impl Kalla for Diskkalla {
    fn kontrollera_rot(&self) -> Result<(), Lasfel> {
        // En annan disk kan ha fått samma enhetsbokstav.
        if system::identitet(&self.rot)? != self.identitet {
            return Err(Lasfel::ny(
                "En annan disk finns nu på samma plats",
                "A different drive is now in the same place",
            ));
        }
        // En frånkopplad nätverksenhet kan svara på identiteten ur ett minne.
        self.rot.read_dir()?;
        Ok(())
    }

    fn lista(&self, mapp: &Path) -> Result<Vec<Post>, Lasfel> {
        let mut poster = Vec::new();
        for post in self.rot.join(mapp).read_dir()? {
            let post = post?;
            // Uppgifterna följer med mapplistan, så filen öppnas inte.
            let info = post.metadata()?;
            poster.push(Post {
                namn: post.file_name(),
                typ: typ_av(&info),
            });
        }
        Ok(poster)
    }

    fn oppna(&self, fil: &Path) -> Result<Box<dyn Read + '_>, Lasfel> {
        Ok(Box::new(File::open(self.rot.join(fil))?))
    }
}

/// Så mycket läses åt gången förbi minnet, och till en adress som är jämnt
/// delbar med `JAMN`. Windows kräver det, och 4096 räcker för alla diskar.
const BLOCK: usize = 1 << 20;
const JAMN: usize = 4096;

/// En fil som läses förbi Windows minne i hela block.
struct Diskfil {
    fil: File,
    forbi: bool,
    plats: PathBuf,
    minne: Vec<u8>,
    /// Byte som är hämtade från disken.
    last: u64,
    /// Den del av `minne` som inte är lämnad vidare än.
    oanvant: Range<usize>,
    slut: bool,
}

/// En del nätverk och diskar kan bara läsas på det vanliga sättet.
fn stods_inte(fel: &io::Error) -> bool {
    const ERROR_NOT_SUPPORTED: i32 = 50;
    const ERROR_INVALID_PARAMETER: i32 = 87;
    matches!(
        fel.raw_os_error(),
        Some(ERROR_NOT_SUPPORTED | ERROR_INVALID_PARAMETER)
    )
}

impl Read for Diskfil {
    fn read(&mut self, ut: &mut [u8]) -> io::Result<usize> {
        if self.oanvant.is_empty() && !self.slut {
            let start = self.minne.as_ptr().align_offset(JAMN);
            let block = &mut self.minne[start..start + BLOCK];
            let antal = match self.fil.read(block) {
                Err(fel) if self.forbi && stods_inte(&fel) => {
                    self.forbi = false;
                    self.fil = File::open(&self.plats)?;
                    self.fil.seek(SeekFrom::Start(self.last))?;
                    self.fil.read(block)?
                }
                svar => svar?,
            };
            self.last += antal as u64;
            self.oanvant = start..start + antal;
            // Bara det sista blocket kan sluta på en ojämn plats, och därifrån
            // går det inte att läsa vidare.
            self.slut = antal == 0 || (self.forbi && antal % JAMN != 0);
        }
        let antal = ut.len().min(self.oanvant.len());
        let start = self.oanvant.start;
        ut[..antal].copy_from_slice(&self.minne[start..start + antal]);
        self.oanvant.start += antal;
        Ok(antal)
    }
}

fn typ_av(info: &Metadata) -> Typ {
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

/// Namnet i den form som används för att para ihop filer: NFC och gemener.
pub fn namnnyckel(namn: &OsStr) -> String {
    match namn.to_str().and_then(system::nfc) {
        Some(text) => text.chars().flat_map(char::to_lowercase).collect(),
        // Ogiltig Unicode. Snedstrecket kan inte finnas i ett riktigt namn.
        None => format!("/{namn:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `BILDSYNK_DELNING` är en delad mapp som bara finns när GitHub bygger.
    #[test]
    fn filer_lases_forbi_minnet() {
        let mapp = testdata::Testmapp::ny();
        let stor = vec![7; BLOCK * 2 + 10];
        mapp.skriv("stor.bin", &stor, testdata::AR_2010)
            .skriv("jamn.bin", &stor[..BLOCK], testdata::AR_2010)
            .skriv("tom.bin", b"", testdata::AR_2010);
        let las = |kalla: &Diskkalla, fil: &str| {
            let mut last = Vec::new();
            let mut lasare = kalla.oppna_forbi_minnet(Path::new(fil)).unwrap();
            lasare.read_to_end(&mut last).unwrap();
            last
        };
        let kalla = Diskkalla::ny(mapp.rot()).unwrap();
        assert!(las(&kalla, "stor.bin") == stor);
        assert!(las(&kalla, "jamn.bin") == stor[..BLOCK]);
        assert!(las(&kalla, "tom.bin").is_empty());
        if let Some(delning) = std::env::var_os("BILDSYNK_DELNING") {
            let kalla = Diskkalla::ny(Path::new(&delning)).unwrap();
            assert_eq!(las(&kalla, "olika.jpg"), b"gammal");
        }
    }
}
