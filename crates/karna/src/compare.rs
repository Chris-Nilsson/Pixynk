//! Jämför två sidor och delar in skillnaderna i kategorier.
//!
//! En fil jämförs bara med filen på samma plats på den andra sidan. Ingen sida
//! antas vara originalet.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::bild::{jpeginfo, Bildinfo, Format, Radata, Radatafel, Radatalasare};
use crate::datum::orimlig;
use crate::filter::Filter;
use crate::inspect::{filsumma, jpegsumma, Innehallsfel, Summa};
use crate::judge::{bedom, Bedomning};
use crate::kalla::{Kalla, Lasfel, Tid};
use crate::scan::{las_in, mapp_av, Fil, Inlasning, Nyckel, Olast, Skanningsfel};
use crate::urval::Urval;

/// Vissa diskar sparar tiden med två sekunders noggrannhet.
const TOLERANS: u64 = 2 * Tid::SEKUND;
const TIMME: u64 = 3600 * Tid::SEKUND;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sida {
    A,
    B,
}

/// Samma fil på båda sidor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Par {
    pub a: Fil,
    pub b: Fil,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Skillnad {
    /// Innehållet är lika. `en_timme` tyder på sommartid.
    BaraDatum {
        en_timme: bool,
    },
    BaraBildinformation,
    /// Sidor i `trasig` har en JPEG som inte är hel.
    Innehall {
        trasig: Vec<Sida>,
    },
    /// Filerna är olika, men det gick inte att avgöra om bilderna är det.
    OkandBilddata {
        orsak: Lasfel,
    },
    KundeInteLasas {
        sida: Sida,
        orsak: Lasfel,
    },
}

/// Två filer som skiljer sig åt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jamford {
    pub par: Par,
    pub skillnad: Skillnad,
    /// Uppgifter ur bilderna på A och B. Saknas för andra filer.
    pub bild: Option<[Bildinfo; 2]>,
    pub bedomning: Bedomning,
}

/// Många filer i samma mapp som bara finns på ena sidan. Kan vara nya filer,
/// eller en mapp som har raderats på den andra sidan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Samling {
    pub finns_pa: Sida,
    pub mapp: PathBuf,
    pub antal: usize,
    pub storlek: u64,
    /// Om hela mappen saknas på den andra sidan.
    pub mappen_saknas: bool,
}

const MANGA: usize = 10;

/// Vilka mappar som finns på vilken sida. Bara de valda mapparna.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mapplage {
    pub bada: Vec<Nyckel>,
    pub bara_pa_a: BTreeSet<Nyckel>,
    pub bara_pa_b: BTreeSet<Nyckel>,
}

/// Filer på samma sida vars namn bara skiljer i stora och små bokstäver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Krock {
    pub a: Vec<Fil>,
    pub b: Vec<Fil>,
}

/// En fil vars motsvarighet inte går att bedöma, eftersom platsen på den
/// andra sidan inte lästes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Okand {
    pub finns_pa: Sida,
    pub fil: Fil,
    pub olast: Olast,
}

#[derive(Debug, Default)]
pub struct Resultat {
    /// Samma sökväg, storlek och tid. Innehållet är inte kontrollerat.
    pub ser_likadana_ut: Vec<Par>,
    pub skillnader: Vec<Jamford>,
    pub bara_pa_a: Vec<Fil>,
    pub bara_pa_b: Vec<Fil>,
    /// Mappar som bara finns på A, och där det inte finns någon fil eller
    /// undermapp som visas. De andra syns genom sina filer.
    pub tomma_pa_a: Vec<PathBuf>,
    pub tomma_pa_b: Vec<PathBuf>,
    pub mappar: Mapplage,
    pub krockar: Vec<Krock>,
    pub okanda: Vec<Okand>,
    pub samlingar: Vec<Samling>,
    pub a: Sidinfo,
    pub b: Sidinfo,
}

#[derive(Debug, Default)]
pub struct Sidinfo {
    pub antal: u64,
    pub storlek: u64,
    pub dolda: BTreeMap<String, crate::scan::Dolda>,
    pub olasta: Vec<Olast>,
    /// Mappar som har kryssats ur och därför inte är jämförda.
    pub bortvalda: u64,
    /// Filer som är ändrade före 1980 eller i framtiden.
    pub orimlig_tid: Vec<PathBuf>,
}

/// Varför jämförelsen avbröts. Inget delresultat lämnas ut.
#[derive(Debug, PartialEq, Eq)]
pub enum Avbrott {
    Avbruten,
    SidanBorta { sida: Sida, orsak: Lasfel },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Forlopp {
    /// Antal filer som hittills har hittats på båda sidor.
    Laser { filer: u64 },
    Jamfor {
        klara: usize,
        totalt: usize,
        /// Byte som är lästa, och som mest behöver läsas.
        lasta: u64,
        att_lasa: u64,
        /// Filen som läses just nu, som den heter i mappen.
        fil: PathBuf,
    },
}

/// Kommer ihåg kontrollsummor från en jämförelse som inte blev klar.
pub trait Summinne: Sync {
    fn hamta(&self, sida: Sida, fil: &Fil) -> Option<Summa>;
    fn spara(&self, sida: Sida, fil: &Fil, summa: &Summa);
}

/// Svarar på om en verifiering har varnat för filen.
pub type Misstankt<'a> = dyn Fn(Sida, &Fil) -> bool + Sync + 'a;

/// Vad som jämförs, och hur.
pub struct Villkor<'a> {
    pub filter: &'a Filter,
    pub urval: &'a Urval,
    /// Läser RAW. Utan den går RAW-bilder inte att bedöma.
    pub radata: Option<&'a dyn Radatalasare>,
    pub nu: Tid,
    /// Om sidorna ligger på olika diskar, som kan läsas samtidigt.
    pub olika_diskar: bool,
    pub minne: Option<&'a dyn Summinne>,
    /// Filer som en verifiering har varnat för. De jämförs på innehållet, även
    /// om storlek och tid är lika.
    pub misstankt: Option<&'a Misstankt<'a>>,
}

/// Jämför två sidor. `fortsatt` får förloppet och svarar nej för att avbryta.
pub fn jamfor(
    a: &dyn Kalla,
    b: &dyn Kalla,
    villkor: &Villkor,
    fortsatt: &(dyn Fn(Forlopp) -> bool + Sync),
) -> Result<Resultat, Avbrott> {
    let (in_a, in_b) = las_in_bada(a, b, (villkor.filter, villkor.urval), fortsatt)?;
    let mut jamforare = Jamforare {
        a,
        b,
        in_a: &in_a,
        in_b: &in_b,
        villkor,
        fortsatt,
        resultat: Resultat::default(),
        ensam_a: BTreeMap::new(),
        ensam_b: BTreeMap::new(),
        lasta: AtomicU64::new(0),
    };
    jamforare.para_ihop()?;
    // Försvann en sida på slutet går inte resultatet att lita på.
    jamforare.kontrollera_rot(Sida::A)?;
    jamforare.kontrollera_rot(Sida::B)?;

    let Jamforare {
        mut resultat,
        ensam_a,
        ensam_b,
        ..
    } = jamforare;
    resultat.samlingar = samlingar(Sida::A, &ensam_a, &in_a, &in_b);
    resultat
        .samlingar
        .extend(samlingar(Sida::B, &ensam_b, &in_b, &in_a));
    let urval = villkor.urval;
    resultat.mappar.bara_pa_a = ensamma_mappar(&in_a, &in_b, urval);
    resultat.mappar.bara_pa_b = ensamma_mappar(&in_b, &in_a, urval);
    resultat.tomma_pa_a = tomma(&resultat.mappar.bara_pa_a, &in_a);
    resultat.tomma_pa_b = tomma(&resultat.mappar.bara_pa_b, &in_b);
    let pa_bada = |mapp: &&Nyckel| urval.vald(mapp) && in_b.mapp_finns(mapp);
    resultat.mappar.bada = in_a.mappar.keys().filter(pa_bada).cloned().collect();
    resultat.bara_pa_a = ensam_a.into_values().collect();
    resultat.bara_pa_b = ensam_b.into_values().collect();
    resultat.a = sidinfo(in_a, villkor.nu);
    resultat.b = sidinfo(in_b, villkor.nu);
    Ok(resultat)
}

fn sidinfo(inlasning: Inlasning, nu: Tid) -> Sidinfo {
    Sidinfo {
        orimlig_tid: inlasning
            .filer
            .into_values()
            .flatten()
            .filter(|fil| orimlig(fil.andrad, nu).is_some())
            .map(|fil| fil.sokvag)
            .collect(),
        antal: inlasning.antal,
        storlek: inlasning.storlek,
        dolda: inlasning.dolda,
        bortvalda: inlasning.bortvalda,
        olasta: inlasning.olasta.into_values().collect(),
    }
}

/// Mappar med många ensamma filer, och alla mappar som saknas på den andra
/// sidan. En sådan mapp räknas ihop med sina undermappar.
fn samlingar(
    sida: Sida,
    ensamma: &BTreeMap<Nyckel, Fil>,
    egen: &Inlasning,
    andra: &Inlasning,
) -> Vec<Samling> {
    let mut mappar: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for (nyckel, fil) in ensamma {
        let mut mapp = mapp_av(nyckel);
        while !andra.mapp_finns(mapp) && !andra.mapp_finns(mapp_av(mapp)) {
            mapp = mapp_av(mapp);
        }
        let (antal, storlek) = mappar.entry(mapp).or_default();
        *antal += 1;
        *storlek += fil.storlek;
    }
    mappar
        .into_iter()
        // En mapp som saknas helt visas alltid, även med en enda fil.
        .filter(|(mapp, (antal, _))| *antal >= MANGA || !andra.mapp_finns(mapp))
        .map(|(mapp, (antal, storlek))| Samling {
            finns_pa: sida,
            mapp: egen.mappens_sokvag(mapp).to_owned(),
            antal,
            storlek,
            mappen_saknas: !andra.mapp_finns(mapp),
        })
        .collect()
}

/// Mapparna som bara finns på den ena sidan. Gick en plats inte att läsa sägs
/// inget om den.
fn ensamma_mappar(egen: &Inlasning, andra: &Inlasning, urval: &Urval) -> BTreeSet<Nyckel> {
    let last = |mapp: &str| egen.olast_vid(mapp).is_none() && andra.olast_vid(mapp).is_none();
    (egen.mappar.keys())
        .filter(|mapp| urval.vald(mapp) && !andra.mapp_finns(mapp) && last(mapp))
        .cloned()
        .collect()
}

/// De av mapparna som varken har filer eller andra av mapparna i sig.
fn tomma(mappar: &BTreeSet<Nyckel>, egen: &Inlasning) -> Vec<PathBuf> {
    let har_nagot = |mapp: &str| {
        let borjan = format!("{mapp}\\");
        let i_mappen = |nyckel: Option<&Nyckel>| nyckel.is_some_and(|n| n.starts_with(&borjan));
        i_mappen(mappar.range(borjan.clone()..).next())
            || i_mappen(egen.filer.range(borjan.clone()..).next().map(|(n, _)| n))
    };
    (mappar.iter())
        .filter(|mapp| !har_nagot(mapp))
        .map(|mapp| egen.mappens_sokvag(mapp).to_owned())
        .collect()
}

/// Läser sidorna samtidigt, eftersom de oftast ligger på olika diskar.
pub fn las_in_bada(
    a: &dyn Kalla,
    b: &dyn Kalla,
    (filter, urval): (&Filter, &Urval),
    fortsatt: &(dyn Fn(Forlopp) -> bool + Sync),
) -> Result<(Inlasning, Inlasning), Avbrott> {
    let antal = [AtomicU64::new(0), AtomicU64::new(0)];
    let las = |kalla: &dyn Kalla, sida: Sida, egen: usize| {
        las_in(kalla, filter, urval, &|filer| {
            antal[egen].store(filer, Ordering::Relaxed);
            let filer = filer + antal[1 - egen].load(Ordering::Relaxed);
            fortsatt(Forlopp::Laser { filer })
        })
        .map_err(|fel| match fel {
            Skanningsfel::Avbruten => Avbrott::Avbruten,
            Skanningsfel::Borta(orsak) => Avbrott::SidanBorta { sida, orsak },
        })
    };
    let (in_a, in_b) = std::thread::scope(|trad| {
        let trad_b = trad.spawn(|| las(b, Sida::B, 1));
        let in_a = las(a, Sida::A, 0);
        let in_b = match trad_b.join() {
            Ok(in_b) => in_b,
            Err(panik) => std::panic::resume_unwind(panik),
        };
        (in_a, in_b)
    });
    Ok((in_a?, in_b?))
}

/// Vad som skiljer, eller vilken sida som inte gick att läsa.
type Granskning = Result<(Skillnad, Option<[Bildinfo; 2]>), (Sida, Lasfel)>;

struct Jamforare<'a> {
    a: &'a dyn Kalla,
    b: &'a dyn Kalla,
    in_a: &'a Inlasning,
    in_b: &'a Inlasning,
    villkor: &'a Villkor<'a>,
    fortsatt: &'a (dyn Fn(Forlopp) -> bool + Sync),
    resultat: Resultat,
    /// Filer som saknas på samma plats på den andra sidan.
    ensam_a: BTreeMap<Nyckel, Fil>,
    ensam_b: BTreeMap<Nyckel, Fil>,
    /// Byte som är lästa sedan den första filen.
    lasta: AtomicU64,
}

impl Jamforare<'_> {
    fn para_ihop(&mut self) -> Result<(), Avbrott> {
        let mut att_jamfora = Vec::new();
        let nycklar: BTreeSet<&Nyckel> = self
            .in_a
            .filer
            .keys()
            .chain(self.in_b.filer.keys())
            .collect();
        for nyckel in nycklar {
            let a = self.in_a.filer.get(nyckel).map_or(&[][..], Vec::as_slice);
            let b = self.in_b.filer.get(nyckel).map_or(&[][..], Vec::as_slice);
            match (a, b) {
                ([a], [b]) => {
                    let misstankt = (self.villkor.misstankt)
                        .is_some_and(|misstankt| misstankt(Sida::A, a) || misstankt(Sida::B, b));
                    let lika = ser_likadana_ut(a, b) && !misstankt;
                    let par = Par {
                        a: a.clone(),
                        b: b.clone(),
                    };
                    match lika {
                        true => self.resultat.ser_likadana_ut.push(par),
                        false => att_jamfora.push(par),
                    }
                }
                ([a], []) => self.ensam(Sida::A, nyckel, a),
                ([], [b]) => self.ensam(Sida::B, nyckel, b),
                _ => self.resultat.krockar.push(Krock {
                    a: a.to_vec(),
                    b: b.to_vec(),
                }),
            }
        }
        let totalt = att_jamfora.len();
        let att_lasa = att_jamfora.iter().map(lasmangd).sum();
        let mut klart = 0;
        for (klara, par) in att_jamfora.into_iter().enumerate() {
            let efter = klart + lasmangd(&par);
            self.lasta.store(klart, Ordering::Relaxed);
            klart = efter;
            // `lasta` är här det mesta som ska visas medan paret läses.
            let forlopp = Forlopp::Jamfor {
                klara,
                totalt,
                lasta: efter,
                att_lasa,
                fil: par.a.sokvag.clone(),
            };
            if !self.fortsatt(&forlopp) {
                return Err(Avbrott::Avbruten);
            }
            self.jamfor_par(par, &forlopp)?;
        }
        Ok(())
    }

    /// Fyller i hur mycket som är läst just nu.
    fn fortsatt(&self, forlopp: &Forlopp) -> bool {
        (self.fortsatt)(match forlopp.clone() {
            Forlopp::Jamfor {
                klara,
                totalt,
                lasta,
                att_lasa,
                fil,
            } => Forlopp::Jamfor {
                klara,
                totalt,
                lasta: self.lasta.load(Ordering::Relaxed).min(lasta),
                att_lasa,
                fil,
            },
            annat => annat,
        })
    }

    fn ensam(&mut self, sida: Sida, nyckel: &str, fil: &Fil) {
        let (andra, ensamma) = match sida {
            Sida::A => (self.in_b, &mut self.ensam_a),
            Sida::B => (self.in_a, &mut self.ensam_b),
        };
        if let Some(olast) = andra.olast_vid(nyckel) {
            self.resultat.okanda.push(Okand {
                finns_pa: sida,
                fil: fil.clone(),
                olast: olast.clone(),
            });
        } else {
            ensamma.insert(nyckel.to_owned(), fil.clone());
        }
    }

    fn jamfor_par(&mut self, par: Par, forlopp: &Forlopp) -> Result<(), Avbrott> {
        let (skillnad, bild) = match self.granska(&par, forlopp)? {
            Ok(svar) => svar,
            Err((sida, orsak)) => (Skillnad::KundeInteLasas { sida, orsak }, None),
        };
        // En fil som var misstänkt kan ha blivit utbytt mot en hel.
        if matches!(skillnad, Skillnad::BaraDatum { .. }) && ser_likadana_ut(&par.a, &par.b) {
            self.resultat.ser_likadana_ut.push(par);
            return Ok(());
        }
        let bedomning = bedom(&par, &skillnad, bild.as_ref(), self.villkor.nu);
        self.resultat.skillnader.push(Jamford {
            par,
            skillnad,
            bild,
            bedomning,
        });
        Ok(())
    }

    /// Öppnar filerna och avgör vad som skiljer. Det inre felet säger vilken
    /// sida som inte gick att läsa.
    fn granska(&self, par: &Par, forlopp: &Forlopp) -> Result<Granskning, Avbrott> {
        let format = match (Format::av(&par.a), Format::av(&par.b)) {
            (a, b) if a == b => a,
            _ => Format::Annat,
        };
        let samma_storlek = par.a.storlek == par.b.storlek;
        if !samma_storlek && format == Format::Annat {
            return Ok(Ok((Skillnad::Innehall { trasig: vec![] }, None)));
        }
        for (sida, fil) in [(Sida::A, &par.a), (Sida::B, &par.b)] {
            if fil.bara_i_molnet {
                let orsak =
                    Lasfel::ny("Filen finns bara i molnet", "The file is only in the cloud");
                return Ok(Err((sida, orsak)));
            }
        }
        if samma_storlek {
            let [a, b] = match self.bada(par, |sida, fil| self.summa(sida, fil, forlopp))? {
                Ok(summor) => summor,
                Err(fel) => return Ok(Err(fel)),
            };
            if a == b {
                let skillnad = par.a.andrad.skillnad(par.b.andrad);
                let skillnad = Skillnad::BaraDatum {
                    en_timme: skillnad.abs_diff(TIMME) <= TOLERANS,
                };
                return Ok(Ok((skillnad, None)));
            }
        }
        match format {
            Format::Jpeg => self.granska_jpeg(par, forlopp),
            Format::Exiftool => self.granska_radata(par, forlopp),
            Format::Annat => Ok(Ok((Skillnad::Innehall { trasig: vec![] }, None))),
        }
    }

    fn granska_jpeg(&self, par: &Par, forlopp: &Forlopp) -> Result<Granskning, Avbrott> {
        let nu = self.villkor.nu;
        let svar = self.bada(par, |sida, fil| {
            let summa = match self.las(sida, fil, forlopp, |l, f| jpegsumma(l, f))? {
                Ok(summa) => summa,
                Err(fel) => return Ok(Err(fel)),
            };
            let info = self.las(sida, fil, forlopp, |l, _| {
                jpeginfo(l, nu).map_err(Innehallsfel::Las)
            })?;
            Ok(info.map(|info| (summa, info)))
        })?;
        let [(a, info_a), (b, info_b)] = match svar {
            Ok(svar) => svar,
            Err(fel) => return Ok(Err(fel)),
        };
        let skillnad = if a.is_some() && a == b {
            Skillnad::BaraBildinformation
        } else {
            let trasig = [(Sida::A, a), (Sida::B, b)]
                .into_iter()
                .filter(|(_, summa)| summa.is_none())
                .map(|(sida, _)| sida)
                .collect();
            Skillnad::Innehall { trasig }
        };
        Ok(Ok((skillnad, Some([info_a, info_b]))))
    }

    fn granska_radata(&self, par: &Par, forlopp: &Forlopp) -> Result<Granskning, Avbrott> {
        let okand = |orsak| (Skillnad::OkandBilddata { orsak }, None);
        let Some(program) = self.villkor.radata else {
            let orsak = Lasfel::ny(
                "ExifTool saknas bredvid appen",
                "ExifTool is missing next to the app",
            );
            return Ok(Ok(okand(orsak)));
        };
        let svar = self.bada(par, |sida, fil| {
            self.las(sida, fil, forlopp, |l, f| match program.las(l, f) {
                Ok(radata) => Ok(Ok(radata)),
                Err(Radatafel::Program(fel)) => Ok(Err(fel)),
                Err(Radatafel::Innehall(fel)) => Err(fel),
            })
        })?;
        let [a, b]: [Radata; 2] = match svar {
            Ok([Ok(a), Ok(b)]) => [a, b],
            Ok([Err(fel), _] | [_, Err(fel)]) => return Ok(Ok(okand(fel))),
            Err(fel) => return Ok(Err(fel)),
        };
        let skillnad = match (a.bilddata, b.bilddata) {
            (Some(a), Some(b)) if a == b => Skillnad::BaraBildinformation,
            (Some(_), Some(_)) => Skillnad::Innehall { trasig: vec![] },
            _ => Skillnad::OkandBilddata {
                orsak: Lasfel::ny(
                    "Bilden gick inte att tolka",
                    "The picture could not be interpreted",
                ),
            },
        };
        let nu = self.villkor.nu;
        Ok(Ok((skillnad, Some([a.info(nu), b.info(nu)]))))
    }

    /// Läser samma sak på båda sidor, samtidigt om de ligger på olika diskar.
    fn bada<T: Send>(
        &self,
        par: &Par,
        las: impl Fn(Sida, &Fil) -> Result<Result<T, Lasfel>, Avbrott> + Sync,
    ) -> Result<Result<[T; 2], (Sida, Lasfel)>, Avbrott> {
        let (a, b) = if self.villkor.olika_diskar {
            std::thread::scope(|trad| {
                let b = trad.spawn(|| las(Sida::B, &par.b));
                let a = las(Sida::A, &par.a);
                match b.join() {
                    Ok(b) => (a, b),
                    Err(panik) => std::panic::resume_unwind(panik),
                }
            })
        } else {
            let a = match las(Sida::A, &par.a)? {
                Ok(a) => a,
                Err(fel) => return Ok(Err((Sida::A, fel))),
            };
            (Ok(Ok(a)), las(Sida::B, &par.b))
        };
        Ok(match (a?, b?) {
            (Ok(a), Ok(b)) => Ok([a, b]),
            (Err(fel), _) => Err((Sida::A, fel)),
            (_, Err(fel)) => Err((Sida::B, fel)),
        })
    }

    fn summa(
        &self,
        sida: Sida,
        fil: &Fil,
        forlopp: &Forlopp,
    ) -> Result<Result<Summa, Lasfel>, Avbrott> {
        if let Some(summa) = self.villkor.minne.and_then(|m| m.hamta(sida, fil)) {
            self.lasta.fetch_add(fil.storlek, Ordering::Relaxed);
            return Ok(Ok(summa));
        }
        let svar = self.las(sida, fil, forlopp, |lasare, fortsatt| {
            filsumma(lasare, fortsatt)
        })?;
        if let (Ok(summa), Some(minne)) = (&svar, self.villkor.minne) {
            minne.spara(sida, fil, summa);
        }
        Ok(svar)
    }

    /// Yttre felet avbryter hela jämförelsen, det inre gäller bara filen.
    fn las<T>(
        &self,
        sida: Sida,
        fil: &Fil,
        forlopp: &Forlopp,
        las: impl FnOnce(&mut dyn Read, &dyn Fn() -> bool) -> Result<T, Innehallsfel>,
    ) -> Result<Result<T, Lasfel>, Avbrott> {
        let fortsatt = || self.fortsatt(forlopp);
        let svar = match self.kalla(sida).oppna(&fil.sokvag) {
            Ok(fil) => las(
                &mut Raknare {
                    fil,
                    lasta: &self.lasta,
                },
                &fortsatt,
            ),
            Err(fel) => Err(Innehallsfel::Las(fel)),
        };
        match svar {
            Ok(varde) => Ok(Ok(varde)),
            Err(Innehallsfel::Avbruten) => Err(Avbrott::Avbruten),
            Err(Innehallsfel::Las(fel)) => {
                self.kontrollera_rot(sida)?;
                Ok(Err(fel))
            }
        }
    }

    fn kalla(&self, sida: Sida) -> &dyn Kalla {
        match sida {
            Sida::A => self.a,
            Sida::B => self.b,
        }
    }

    fn kontrollera_rot(&self, sida: Sida) -> Result<(), Avbrott> {
        self.kalla(sida)
            .kontrollera_rot()
            .map_err(|orsak| Avbrott::SidanBorta { sida, orsak })
    }
}

/// Räknar det som läses, så att förloppet kan visas.
struct Raknare<'a> {
    fil: Box<dyn Read + 'a>,
    lasta: &'a AtomicU64,
}

impl Read for Raknare<'_> {
    fn read(&mut self, buffert: &mut [u8]) -> io::Result<usize> {
        let antal = self.fil.read(buffert)?;
        self.lasta.fetch_add(antal as u64, Ordering::Relaxed);
        Ok(antal)
    }
}

/// Så många byte som jämförelsen av paret troligen läser.
fn lasmangd(par: &Par) -> u64 {
    let oppnas = par.a.storlek == par.b.storlek || Format::av(&par.a) != Format::Annat;
    if oppnas && !par.a.bara_i_molnet && !par.b.bara_i_molnet {
        par.a.storlek + par.b.storlek
    } else {
        0
    }
}

/// Samma storlek och ändringstid. Innehållet är inte läst.
pub fn ser_likadana_ut(a: &Fil, b: &Fil) -> bool {
    a.storlek == b.storlek && a.andrad.skillnad(b.andrad) <= TOLERANS
}
