//! Den enda modulen som skriver. Den skriver `profiler.json`, `paborjad.txt`,
//! `kopiering.json`, verifieringens kontrollsummor, minnet av filer
//! som har funnits på båda sidor och hur schemat har gått i appens egen mapp,
//! och rapporter i en mapp som användaren väljer. Den vägrar om platsen ligger
//! i en mapp som jämförs, och skriver aldrig över en rapport.

#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;
#[cfg(not(windows))]
use std::fs::TryLockError;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use karna::inspect::Summa;
use karna::kalla::{Diskkalla, Lasfel, Overlapp};
use karna::skriv;
use karna::text::Text;
use serde::{Deserialize, Serialize};

use crate::mappval::oppningsfel;
use crate::profil::{Mapp, Mappar, Profil};
use crate::schema::Schema;

const FILNAMN: &str = "profiler.json";
const FORMAT: u32 = 1;
const PABORJAD: &str = "paborjad.txt";
/// Mapparna som användaren har slagit på kopiering för.
const KOPIERING: &str = "kopiering.json";
/// Så länge sparas kontrollsummorna från en jämförelse som inte blev klar.
const SPARAS: Duration = Duration::from_secs(7 * 24 * 3600);

#[derive(Serialize, Deserialize)]
struct Innehall<P> {
    format: u32,
    profiler: Vec<P>,
}

/// Version 0.12.0 hade högst ett schema per profil.
#[derive(Deserialize)]
struct SparadProfil {
    #[serde(flatten)]
    profil: Profil,
    schema: Option<Schema>,
}

#[derive(Default, Serialize, Deserialize)]
struct Kopiering {
    tillatna: Vec<(Mapp, Mapp)>,
    /// Nätverksmapparna som användaren dessutom har kryssat i, var för sig.
    #[serde(default)]
    natverk: Vec<(Mapp, Mapp, Sida)>,
    /// Mapparna där filer får flyttas till papperskorgen och tillbaka.
    #[serde(default)]
    papperskorg: Vec<(Mapp, Mapp)>,
    /// Mapparna där papperskorgen har legat, den nuvarande sist. En tom text
    /// är den vanliga platsen.
    #[serde(default)]
    korgplatser: Vec<(Mapp, Mapp, Sida, String)>,
}

impl Kopiering {
    /// Att stänga av allt för två mappar stänger också av nätverket.
    fn stada_natverk(&mut self, a: &Mapp, b: &Mapp) {
        let finns = |(x, y): &(Mapp, Mapp)| (x, y) == (a, b);
        if !self.tillatna.iter().chain(&self.papperskorg).any(finns) {
            self.natverk.retain(|(x, y, _)| (x, y) != (a, b));
        }
    }
}

fn satt(lista: &mut Vec<(Mapp, Mapp)>, a: &Mapp, b: &Mapp, pa: bool) {
    lista.retain(|(x, y)| (x, y) != (a, b));
    if pa {
        lista.push((a.clone(), b.clone()));
    }
}

/// En av de två mapparna i ett par.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sida {
    Kalla,
    Mal,
}

/// Vad användaren har kryssat i för ett par. Allt är av från början.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tillatet {
    pub kopiering: bool,
    /// Att flytta filer till papperskorgen, återställa dem och radera dem.
    pub papperskorg: bool,
    /// Källan respektive målet på nätverket, för det som är tillåtet ovan.
    pub natverk: [bool; 2],
}

/// Sparar en rapport i `mal`, som inte får ligga i någon av `jamforda`.
pub fn spara_ny_fil(
    mal: &Path,
    namn: &str,
    text: &str,
    jamforda: &[&Diskkalla],
) -> Result<PathBuf, Text> {
    let mapp = Diskkalla::ny(mal).map_err(|e| oppningsfel(mal, &e))?;
    if jamforda.iter().any(|kalla| kalla.innehaller(&mapp)) {
        return Err(Text::ny(
            "Filen kan inte sparas där, eftersom mappen ingår i jämförelsen. \
             Välj en mapp utanför mapparna som jämförs.",
            "The file cannot be saved there, because the folder is part of the comparison. \
             Choose a folder outside the folders being compared.",
        ));
    }
    let fil = mapp.vanlig_sokvag(Path::new(namn));
    let spara = || -> std::io::Result<()> {
        let mut fil = File::create_new(&fil)?;
        fil.write_all(text.as_bytes())?;
        karna::till_disken(&fil)
    };
    spara().map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => {
            Text::av(|s| skriv!(s, "{} finns redan", "{} already exists", fil.display()))
        }
        _ => Text::av(|s| {
            skriv!(
                s,
                "Filen kunde inte sparas: {e}",
                "The file could not be saved: {e}"
            )
        }),
    })?;
    Ok(fil)
}

/// Kontrollsummor från en jämförelse som inte blev klar, så att nästa inte
/// behöver läsa om samma filer. Tas bort när jämförelsen är klar.
pub struct Paborjad {
    fil: Mutex<File>,
    plats: PathBuf,
    summor: HashMap<String, Summa>,
}

/// Sist på varje rad. En rad som skrevs när strömmen gick saknar det.
const RADSLUT: &str = "\t.";

impl Paborjad {
    fn oppna(plats: PathBuf) -> std::io::Result<Self> {
        let gammal = fs::metadata(&plats)
            .and_then(|m| m.modified())
            .is_ok_and(|tid| tid.elapsed().is_ok_and(|alder| alder > SPARAS));
        let text = if gammal {
            Vec::new()
        } else {
            fs::read(&plats).unwrap_or_default()
        };
        let summor = String::from_utf8_lossy(&text)
            .lines()
            .filter_map(|rad| {
                let (summa, nyckel) = rad.strip_suffix(RADSLUT)?.split_once('\t')?;
                Some((nyckel.to_owned(), karna::inspect::summa_av_text(summa)?))
            })
            .collect();
        let mut fil = File::options()
            .create(true)
            .append(!gammal)
            .write(true)
            .truncate(gammal)
            .open(&plats)?;
        // Skiljer nya rader från en rad som inte blev klar.
        fil.write_all(b"\n")?;
        Ok(Self {
            fil: Mutex::new(fil),
            plats,
            summor,
        })
    }

    pub fn hamta(&self, nyckel: &str) -> Option<Summa> {
        self.summor.get(nyckel).copied()
    }

    pub fn spara(&self, nyckel: &str, summa: &Summa) {
        let rad = format!(
            "{}\t{nyckel}{RADSLUT}\n",
            karna::inspect::summa_som_text(summa)
        );
        let mut fil = self.fil.lock().unwrap_or_else(PoisonError::into_inner);
        // Går det inte läses filen om nästa gång. Jämförelsen påverkas inte.
        let _ = fil.write_all(rad.as_bytes());
    }

    /// Jämförelsen är klar. Nästa läser allt på nytt.
    pub fn klar(self) {
        drop(self.fil);
        let _ = fs::remove_file(self.plats);
    }
}

/// En fil i appens egen mapp som får en rad i taget.
pub struct Radlogg(Mutex<File>);

impl Radlogg {
    pub fn rad(&self, rad: &str) {
        let mut fil = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Går det inte läses filen om nästa gång.
        let _ = fil.write_all(format!("{rad}\n").as_bytes());
    }
}

/// Appens egen mapp.
#[derive(Clone)]
pub struct Lager {
    mapp: PathBuf,
}

impl Lager {
    pub fn ny(mapp: PathBuf) -> Self {
        Self { mapp }
    }

    pub fn profiler(&self) -> Result<Vec<Profil>, Text> {
        let fil = self.mapp.join(FILNAMN);
        let fel = |orsak: Text| {
            Text::av(|s| {
                skriv!(
                    s,
                    "Profilerna i {} kan inte läsas: {}",
                    "The profiles in {} cannot be read: {}",
                    fil.display(),
                    orsak.pa(s)
                )
            })
        };
        let text = match fs::read(&fil) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(fel(Text::lika(&e.to_string()))),
        };
        let innehall: Innehall<SparadProfil> =
            serde_json::from_slice(&text).map_err(|e| fel(Text::lika(&e.to_string())))?;
        if innehall.format != FORMAT {
            return Err(fel(Text::ny(
                "filen kommer från en annan version av appen",
                "the file comes from a different version of the app",
            )));
        }
        let profiler = innehall.profiler.into_iter().map(|sparad| {
            let mut profil = sparad.profil;
            if let Some(schema) = sparad.schema {
                // Id:t är namnet, eftersom 0.12.0 sparade läget under det.
                let id = profil.namn.clone();
                profil.scheman.push(Schema { id, ..schema });
            }
            profil
        });
        Ok(profiler.collect())
    }

    /// Sparar profilen. `ersatter` är namnet på profilen som ändras, om någon.
    pub fn spara(&self, mut profil: Profil, ersatter: Option<&str>) -> Result<Vec<Profil>, Text> {
        profil.namn = profil.namn.trim().to_owned();
        if profil.namn.is_empty() {
            return Err(Text::ny("Ge profilen ett namn", "Give the profile a name"));
        }
        if profil.par.is_empty() {
            return Err(Text::ny(
                "Välj minst två mappar att jämföra",
                "Select at least two folders to compare",
            ));
        }
        for par in &profil.par {
            self.kontrollera_par(par)?;
        }
        // Går den gamla filen inte att läsa får den inte skrivas över.
        let mut profiler = self.profiler()?;
        let plats = match ersatter {
            Some(namn) => profiler.iter().position(|p| p.namn == namn),
            None => None,
        };
        let upptaget = profiler
            .iter()
            .enumerate()
            .any(|(i, p)| Some(i) != plats && p.namn.to_lowercase() == profil.namn.to_lowercase());
        if upptaget {
            return Err(Text::av(|s| {
                skriv!(
                    s,
                    "Det finns redan en profil som heter {}",
                    "There is already a profile named {}",
                    profil.namn
                )
            }));
        }
        profil.scheman = plats.map_or_else(Vec::new, |i| profiler[i].scheman.clone());
        match plats {
            Some(i) => profiler[i] = profil,
            None => profiler.push(profil),
        }
        self.skriv_profiler(profiler)
    }

    pub fn ta_bort(&self, namn: &str) -> Result<Vec<Profil>, Text> {
        let mut profiler = self.profiler()?;
        profiler.retain(|p| p.namn != namn);
        self.skriv_profiler(profiler)
    }

    /// Ändrar scheman i de sparade profilerna.
    pub(crate) fn andra_scheman<T>(
        &self,
        andra: impl FnOnce(&mut Vec<Profil>) -> Result<T, Text>,
    ) -> Result<T, Text> {
        let mut profiler = self.profiler()?;
        let svar = andra(&mut profiler)?;
        self.skriv_profiler(profiler)?;
        Ok(svar)
    }

    fn kontrollera_par(&self, mappar: &Mappar) -> Result<(), Text> {
        for mapp in [&mappar.a, &mappar.b] {
            if mapp.sokvag.is_empty() {
                return Err(Text::ny(
                    "Välj en mapp både för källa och mål",
                    "Select a folder for both Source and Target",
                ));
            }
            // En mapp som inte går att nå kan inte innehålla appens mapp.
            if let Ok(kalla) = Diskkalla::ny(Path::new(&mapp.sokvag)) {
                self.kontrollera(&kalla)?;
            }
        }
        Ok(())
    }

    /// Vägrar en mapp som appens egen mapp ligger i, eller tvärtom.
    pub fn kontrollera(&self, vald: &Diskkalla) -> Result<(), Text> {
        let egen = self.oppna()?;
        if vald.overlapp(&egen) == Overlapp::Inget {
            return Ok(());
        }
        Err(Text::av(|s| {
            skriv!(
                s,
                "Mappen kan inte väljas, eftersom Pixynk sparar sina egna filer i {}. \
                 Välj en mapp som inte innehåller den.",
                "The folder cannot be selected, because Pixynk saves its own files in {}. \
                 Choose a folder that does not contain it.",
                self.mapp.display()
            )
        }))
    }

    /// `None` om det inte går att skriva. Då fungerar jämförelsen ändå.
    pub fn paborjad(&self) -> Option<Paborjad> {
        self.oppna().ok()?;
        Paborjad::oppna(self.mapp.join(PABORJAD)).ok()
    }

    /// En textfil i appens egen mapp. Tom om den saknas.
    pub fn text(&self, namn: &str) -> Result<String, Text> {
        match fs::read(self.mapp.join(namn)) {
            Ok(text) => Ok(String::from_utf8_lossy(&text).into_owned()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(Text::lika(&e.to_string())),
        }
    }

    /// Var en av appens egna filer ligger.
    pub fn plats(&self, namn: &str) -> PathBuf {
        self.mapp.join(namn)
    }

    pub fn skriv_text(&self, namn: &str, text: &str) -> Result<(), Text> {
        self.skriv_fil(namn, text.as_bytes())
    }

    /// Öppnar en fil som får rader efter hand, tom om `borja_om`.
    pub fn radlogg(&self, namn: &str, borja_om: bool) -> Result<Radlogg, Text> {
        self.oppna()?;
        let fil = File::options()
            .create(true)
            .append(!borja_om)
            .write(true)
            .truncate(borja_om)
            .open(self.mapp.join(namn));
        let logg = Radlogg(Mutex::new(fil.map_err(|e| Text::lika(&e.to_string()))?));
        // Skiljer nya rader från en rad som inte blev klar.
        logg.rad("");
        Ok(logg)
    }

    /// Håller en fil i appens egen mapp för sig själv så länge svaret finns
    /// kvar. `None` om någon annan redan gör det, även ett annat program.
    pub fn las_ensam(&self, namn: &str) -> Result<Option<File>, Text> {
        const ERROR_SHARING_VIOLATION: i32 = 32;
        self.oppna()?;
        let mut val = File::options();
        val.create(true).write(true).truncate(false);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut val, 0);
        let fil = val.open(self.mapp.join(namn));
        #[cfg(not(windows))]
        let fil = match fil.map(|fil| (fil.try_lock(), fil)) {
            Ok((Err(TryLockError::WouldBlock), _)) => return Ok(None),
            Ok((Err(TryLockError::Error(e)), _)) => Err(e),
            Ok((Ok(()), fil)) => Ok(fil),
            Err(e) => Err(e),
        };
        match fil {
            Ok(fil) => Ok(Some(fil)),
            Err(e) if cfg!(windows) && e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
                Ok(None)
            }
            Err(e) => Err(Text::lika(&e.to_string())),
        }
    }

    fn oppna(&self) -> Result<Diskkalla, Text> {
        fs::create_dir_all(&self.mapp)
            .map_err(Lasfel::from)
            .and_then(|()| Diskkalla::ny(&self.mapp))
            .map_err(|e| oppningsfel(&self.mapp, &e))
    }

    /// Vad användaren har kryssat i för just de här mapparna. Går det inte att
    /// läsa är inget tillåtet.
    pub fn tillatet(&self, mappar: &Mappar) -> Tillatet {
        let Ok(kopiering) = self.kopiering() else {
            return Tillatet::default();
        };
        let (a, b) = (&mappar.a, &mappar.b);
        let finns = |lista: &[(Mapp, Mapp)]| lista.iter().any(|(x, y)| (x, y) == (a, b));
        let (kopiera, papperskorg) = (finns(&kopiering.tillatna), finns(&kopiering.papperskorg));
        Tillatet {
            kopiering: kopiera,
            papperskorg,
            natverk: [Sida::Kalla, Sida::Mal].map(|sida| {
                let vald = |(x, y, s): &(Mapp, Mapp, Sida)| (x, y, *s) == (a, b, sida);
                (kopiera || papperskorg) && kopiering.natverk.iter().any(vald)
            }),
        }
    }

    /// Mapparna med de här sökvägarna, om användaren har tillåtit kopiering
    /// mellan dem.
    pub fn tillatna_mappar(&self, sokvagar: &[String; 2]) -> Option<Mappar> {
        let tillatna = self.kopiering().ok()?.tillatna;
        let (a, b) = tillatna
            .into_iter()
            .find(|(a, b)| [&a.sokvag, &b.sokvag] == sokvagar.each_ref())?;
        Some(Mappar {
            a,
            b,
            urval: Default::default(),
        })
    }

    pub fn tillat_kopiering(&self, mappar: &Mappar, pa: bool) -> Result<(), Text> {
        self.andra_kopiering(mappar, |kopiering, a, b| {
            satt(&mut kopiering.tillatna, a, b, pa);
            kopiering.stada_natverk(a, b);
        })
    }

    pub fn tillat_papperskorg(&self, mappar: &Mappar, pa: bool) -> Result<(), Text> {
        self.andra_kopiering(mappar, |kopiering, a, b| {
            satt(&mut kopiering.papperskorg, a, b, pa);
            kopiering.stada_natverk(a, b);
        })
    }

    /// Mapparna som användaren har valt för papperskorgen på en sida, den
    /// nuvarande sist. En tom text är den vanliga platsen.
    pub fn korgplatser(&self, mappar: &Mappar, sida: Sida) -> Vec<String> {
        let valda = self.kopiering().unwrap_or_default().korgplatser;
        valda
            .into_iter()
            .filter(|(x, y, s, _)| (x, y, *s) == (&mappar.a, &mappar.b, sida))
            .map(|(.., plats)| plats)
            .collect()
    }

    pub fn valj_korgplats(&self, mappar: &Mappar, sida: Sida, plats: &str) -> Result<(), Text> {
        self.andra_kopiering(mappar, |kopiering, a, b| {
            let ny = (a.clone(), b.clone(), sida, plats.to_owned());
            kopiering.korgplatser.retain(|vald| *vald != ny);
            kopiering.korgplatser.push(ny);
        })
    }

    pub fn tillat_natverk(&self, mappar: &Mappar, sida: Sida, pa: bool) -> Result<(), Text> {
        self.andra_kopiering(mappar, |kopiering, a, b| {
            kopiering
                .natverk
                .retain(|(x, y, s)| (x, y, *s) != (a, b, sida));
            if pa {
                kopiering.natverk.push((a.clone(), b.clone(), sida));
            }
        })
    }

    fn andra_kopiering(
        &self,
        mappar: &Mappar,
        andra: impl FnOnce(&mut Kopiering, &Mapp, &Mapp),
    ) -> Result<(), Text> {
        let fel = |e: &dyn std::fmt::Display| {
            Text::av(|s| {
                skriv!(
                    s,
                    "Valet kunde inte sparas: {e}",
                    "The choice could not be saved: {e}"
                )
            })
        };
        self.kontrollera_par(mappar)?;
        let mut kopiering = self.kopiering().map_err(|e| fel(&e))?;
        andra(&mut kopiering, &mappar.a, &mappar.b);
        self.skriv(KOPIERING, &kopiering).map_err(|e| fel(&e.sv))
    }

    fn kopiering(&self) -> std::io::Result<Kopiering> {
        match fs::read(self.mapp.join(KOPIERING)) {
            Ok(text) => Ok(serde_json::from_slice(&text)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Kopiering::default()),
            Err(e) => Err(e),
        }
    }

    fn skriv_profiler(&self, profiler: Vec<Profil>) -> Result<Vec<Profil>, Text> {
        let innehall = Innehall {
            format: FORMAT,
            profiler,
        };
        self.skriv(FILNAMN, &innehall).map_err(|e| {
            Text::av(|s| {
                skriv!(
                    s,
                    "Profilen kunde inte sparas: {}",
                    "The profile could not be saved: {}",
                    e.pa(s)
                )
            })
        })?;
        Ok(innehall.profiler)
    }

    fn skriv(&self, namn: &str, innehall: &impl Serialize) -> Result<(), Text> {
        let text = serde_json::to_vec_pretty(innehall).map_err(|e| Text::lika(&e.to_string()))?;
        self.skriv_fil(namn, &text)
    }

    /// Skriver en ny fil först, så att den gamla finns kvar om något går fel.
    pub fn skriv_fil(&self, namn: &str, text: &[u8]) -> Result<(), Text> {
        self.oppna()?;
        let plats = self.mapp.join(namn);
        // Fönstret kan be en körning att sluta medan den själv skriver, även i
        // ett annat program. De får inte dela på den nya filen.
        static SKRIVER: Mutex<()> = Mutex::new(());
        let _ensam = SKRIVER.lock().unwrap_or_else(PoisonError::into_inner);
        let ny = plats.with_extension(format!("{}.ny.json", std::process::id()));
        let spara = || -> std::io::Result<()> {
            let mut fil = File::create(&ny)?;
            fil.write_all(text)?;
            karna::till_disken(&fil)?;
            drop(fil);
            fs::rename(&ny, &plats)
        };
        spara().map_err(|e| Text::lika(&e.to_string()))
    }
}
