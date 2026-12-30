//! Verifiera: läser varje fil helt på båda sidor och jämför innehållet, och
//! nästa gång också med kontrollsummorna från förra gången.
//!
//! En fil vars innehåll har ändrats utan att storlek eller ändringstid har det
//! kan vara skadad. Inget rättas här. Kontrollsummorna sparas i appens egen
//! mapp, en fil för varje mapp som verifieras.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use karna::compare::{las_in_bada, ser_likadana_ut, Avbrott, Forlopp, Sida};
use karna::inspect::{filsumma, summa_av_text, summa_som_text, Innehallsfel, Summa};
use karna::kalla::{namnnyckel, Diskkalla, Kalla, Lasfel, Overlapp};
use karna::lokal_tid;
use karna::scan::{Fil, Inlasning, Orsak};
use karna::skriv;
use karna::text::Text;
use karna::volym::Enhet;
use serde::Serialize;

use crate::granskning::tidpunkt;
use crate::korning::{nu, oppna_par, rubrik};
use crate::lager::{Lager, Radlogg};
use crate::profil::Profil;

/// Så många fynd visas. Antalet visas alltid.
const MAX_FYND: usize = 2000;

/// Sist på varje rad. En rad som skrevs när strömmen gick saknar det.
const RADSLUT: &str = "\t.";
const RUBRIK: &str = "Bildsynk\t1\t";

/// Hur en fil såg ut när den lästes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Last {
    summa: Summa,
    storlek: u64,
    tid: u64,
}

impl Last {
    /// Om filen har samma storlek och tid som då.
    fn galler(&self, fil: &Fil) -> bool {
        (self.storlek, self.tid) == (fil.storlek, fil.andrad.0)
    }
}

/// Kontrollsummor för filerna i en mapp. Nyckeln är sökvägen från mappen.
#[derive(Default)]
struct Summor {
    /// När de sparades, eller när läsningen började.
    nar: String,
    filer: HashMap<String, Last>,
}

impl Summor {
    fn av(text: &str) -> Self {
        let mut summor = Self::default();
        for rad in text.lines() {
            if let Some(nar) = rad.strip_prefix(RUBRIK) {
                nar.trim_end_matches(RADSLUT).clone_into(&mut summor.nar);
            } else if let Some((sokvag, last)) = tolka(rad) {
                summor.filer.insert(sokvag.to_owned(), last);
            }
        }
        summor
    }

    fn text(&self) -> String {
        let mut rader = vec![borjan(&self.nar)];
        rader.extend((self.filer.iter()).map(|(sokvag, last)| rad(sokvag, last)));
        rader.push(String::new());
        rader.join("\n")
    }
}

fn borjan(nar: &str) -> String {
    format!("{RUBRIK}{nar}{RADSLUT}")
}

fn rad(sokvag: &str, last: &Last) -> String {
    let summa = summa_som_text(&last.summa);
    format!("{summa}\t{}\t{}\t{sokvag}{RADSLUT}", last.storlek, last.tid)
}

fn tolka(rad: &str) -> Option<(&str, Last)> {
    let mut delar = rad.strip_suffix(RADSLUT)?.splitn(4, '\t');
    let last = Last {
        summa: summa_av_text(delar.next()?)?,
        storlek: delar.next()?.parse().ok()?,
        tid: delar.next()?.parse().ok()?,
    };
    Some((delar.next()?, last))
}

/// Filerna i appens mapp som hör till en mapp som verifieras.
struct Filnamn {
    /// Summorna från den senaste verifieringen som blev klar.
    klara: String,
    /// Det som är läst i en verifiering som inte är klar.
    paborjade: String,
    /// Filerna som den senaste verifieringen varnade för.
    misstankta: String,
}

impl Filnamn {
    fn ny(mapp: &Diskkalla) -> Result<Self, Text> {
        // Utan enhetsbokstaven, som kan bytas. Serienumret pekar ut disken.
        let sokvag = mapp.vanlig_sokvag(Path::new(""));
        let delar: Vec<_> = (sokvag.components().skip(1))
            .map(|del| namnnyckel(del.as_os_str()))
            .collect();
        let vad = format!("{:08x}\t{}", mapp.volym(), delar.join("\\"));
        let summa = filsumma(vad.as_bytes(), &|| true).map_err(|fel| match fel {
            Innehallsfel::Las(fel) => fel.0,
            Innehallsfel::Avbruten => Text::default(),
        })?;
        let id = &summa_som_text(&summa)[..16];
        Ok(Self {
            klara: format!("verifierat-{id}.txt"),
            paborjade: format!("verifieras-{id}.txt"),
            misstankta: format!("misstankta-{id}.txt"),
        })
    }
}

/// Filer som den senaste verifieringen varnade för. Jämförelsen läser dem,
/// eftersom storlek och tid inte visar att något är fel.
#[derive(Default)]
pub struct Misstankta([Summor; 2]);

impl Misstankta {
    pub(crate) fn las(lager: &Lager, a: &Diskkalla, b: &Diskkalla) -> Self {
        Self([a, b].map(|sida| {
            let text = Filnamn::ny(sida).and_then(|namn| lager.text(&namn.misstankta));
            Summor::av(&text.unwrap_or_default())
        }))
    }

    pub(crate) fn tom(&self) -> bool {
        self.0.iter().all(|sida| sida.filer.is_empty())
    }

    pub(crate) fn galler(&self, sida: Sida, fil: &Fil) -> bool {
        let sida = &self.0[usize::from(sida == Sida::B)];
        (fil.sokvag.to_str())
            .and_then(|sokvag| sida.filer.get(sokvag))
            .is_some_and(|last| last.galler(fil))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sidlage {
    /// Byte som är lästa, och som ska läsas den här gången.
    pub last: u64,
    pub att_lasa: u64,
    pub filer: u64,
    pub alla_filer: u64,
}

/// Hur långt verifieringen har kommit.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Lage {
    /// Tom medan mapparna läses in.
    pub sidor: Option<[Sidlage; 2]>,
    pub sekunder: f64,
    /// Om sidorna läses samtidigt.
    pub samtidigt: bool,
}

#[derive(Default)]
struct Raknare {
    last: AtomicU64,
    att_lasa: AtomicU64,
    filer: AtomicU64,
    alla_filer: AtomicU64,
}

/// Delas mellan verifieringen och fönstret.
#[derive(Default)]
pub struct Styrning {
    avbryt: AtomicBool,
    raknare: [Raknare; 2],
    borjade: std::sync::OnceLock<(Instant, bool)>,
}

impl Styrning {
    pub fn avbryt(&self) {
        self.avbryt.store(true, Relaxed);
    }

    fn fortsatt(&self) -> bool {
        !self.avbryt.load(Relaxed)
    }

    pub fn lage(&self) -> Lage {
        let Some((borjade, samtidigt)) = self.borjade.get() else {
            return Lage::default();
        };
        Lage {
            sidor: Some(self.raknare.each_ref().map(|r| Sidlage {
                last: r.last.load(Relaxed),
                att_lasa: r.att_lasa.load(Relaxed),
                filer: r.filer.load(Relaxed),
                alla_filer: r.alla_filer.load(Relaxed),
            })),
            sekunder: borjade.elapsed().as_secs_f64(),
            samtidigt: *samtidigt,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Slag {
    /// Innehållet är ändrat, men inte storlek eller ändringstid.
    Skadad,
    /// Sidorna skiljer, och inget visar vilken som är rätt.
    Olika,
    /// Filen gick inte att läsa.
    Olast,
}

/// Något att titta på.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fynd {
    pub slag: Slag,
    /// Om det gäller filen i källan respektive i målet.
    pub sidor: [bool; 2],
    /// Vilka sidor som har filen.
    pub finns: [bool; 2],
    pub sokvag: String,
    pub vad: Text,
    /// Filerna på båda sidor, så att de går att visa och godkänna.
    #[serde(skip)]
    filer: [Option<(Fil, Option<Summa>)>; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sidsumma {
    pub filer: u64,
    pub storlek: u64,
    /// Filer som har samma innehåll som vid förra verifieringen.
    pub som_forut: u64,
    /// Filer som bara finns i molnet, och därför inte är lästa.
    pub i_molnet: u64,
}

#[derive(Debug, Serialize)]
pub struct Resultat {
    pub nar: String,
    pub sidor: [Sidsumma; 2],
    /// Filer med samma innehåll på båda sidor.
    pub lika: u64,
    /// Filer som skiljer även i storlek eller tid. Jämförelsen visar dem.
    pub skiljer: u64,
    /// Filer som bara finns på den ena sidan.
    pub ensamma: u64,
    pub antal_fynd: usize,
    pub fynd: Vec<Fynd>,
    #[serde(skip)]
    pub mappar: Option<[Diskkalla; 2]>,
}

/// Vad som är sparat sedan förut för två mappar.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tidigare {
    /// När verifieringen senast blev klar för båda mapparna.
    pub klar: Option<String>,
    /// En verifiering som inte blev klar: när den började och lästa filer.
    pub paborjad: Option<(String, usize)>,
}

fn oppna(
    profil: &Profil,
    par: usize,
    enheter: &[Enhet],
    lager: &Lager,
) -> Result<[Diskkalla; 2], Text> {
    let mappar = profil.par.get(par).ok_or_else(Text::default)?;
    let (a, b) = oppna_par(mappar, enheter, lager, &mut Vec::new())?;
    if a.overlapp(&b) != Overlapp::Inget {
        return Err(Text::ny(
            "Källa och Mål är samma mapp, eller så ligger den ena i den andra",
            "Source and Target are the same folder, or one is inside the other",
        ));
    }
    Ok([a, b])
}

pub fn tidigare(
    profil: &Profil,
    par: usize,
    enheter: &[Enhet],
    lager: &Lager,
) -> Result<Tidigare, Text> {
    let mut klara = Vec::new();
    let mut paborjade = Vec::new();
    for mapp in &oppna(profil, par, enheter, lager)? {
        let namn = Filnamn::ny(mapp)?;
        klara.push(Summor::av(&lager.text(&namn.klara)?).nar);
        paborjade.push(Summor::av(&lager.text(&namn.paborjade)?));
    }
    let filer = paborjade.iter().map(|summor| summor.filer.len()).sum();
    Ok(Tidigare {
        klar: klara.into_iter().min().filter(|nar| !nar.is_empty()),
        paborjad: (paborjade.into_iter())
            .map(|summor| summor.nar)
            .filter(|nar| !nar.is_empty())
            .min()
            .filter(|_| filer > 0)
            .map(|nar| (nar, filer)),
    })
}

/// Allt som hör till den ena sidan medan den läses.
struct Sidan<'a> {
    sida: Sida,
    mapp: &'a Diskkalla,
    inlasning: &'a Inlasning,
    namn: Filnamn,
    /// Summorna från förra gången.
    forut: Summor,
    /// Det som redan är läst den här gången.
    redan: Summor,
    raknare: &'a Raknare,
}

type Lasning = Result<Last, Lasfel>;

enum Stopp {
    Avbruten,
    Borta(Sida, Lasfel),
}

impl Sidan<'_> {
    fn filer(&self) -> impl Iterator<Item = &Fil> {
        self.inlasning.filer.values().flatten()
    }

    fn redan(&self, fil: &Fil) -> Option<Last> {
        let last = self.redan.filer.get(fil.sokvag.to_str()?)?;
        last.galler(fil).then_some(*last)
    }

    /// Vad filen innehöll förra gången, om storlek och tid är desamma.
    fn forut(&self, fil: &Fil) -> Option<Summa> {
        let last = self.forut.filer.get(fil.sokvag.to_str()?)?;
        last.galler(fil).then_some(last.summa)
    }

    fn rakna(&self) {
        let kvar = (self.filer()).filter(|fil| !fil.bara_i_molnet && self.redan(fil).is_none());
        let (antal, storlek) = kvar.fold((0, 0), |(n, summa), fil| (n + 1, summa + fil.storlek));
        self.raknare.alla_filer.store(antal, Relaxed);
        self.raknare.att_lasa.store(storlek, Relaxed);
    }

    /// Läser alla filer som inte redan är lästa.
    fn las(&self, logg: &Radlogg, styrning: &Styrning) -> Result<HashMap<&Path, Lasning>, Stopp> {
        let mut lasta = HashMap::new();
        for fil in self.filer().filter(|fil| !fil.bara_i_molnet) {
            if let Some(last) = self.redan(fil) {
                lasta.insert(&*fil.sokvag, Ok(last));
                continue;
            }
            let mut summa = self.en(fil, styrning, true)?;
            // Läs en gång till innan filen pekas ut. Felet kan ligga i kabeln.
            if let (Ok(forsta), Some(forut)) = (&summa, self.forut(fil)) {
                if *forsta != forut {
                    let andra = self.en(fil, styrning, false)?;
                    summa = match andra {
                        Ok(andra) if andra != *forsta => Err(Lasfel::ny(
                            "Filen gav olika innehåll när den lästes två gånger. \
                             Kontrollera disken, kabeln och nätverket",
                            "The file gave different content when read twice. \
                             Check the drive, the cable and the network",
                        )),
                        andra => andra,
                    };
                }
            }
            let last = summa.map(|summa| Last {
                summa,
                storlek: fil.storlek,
                tid: fil.andrad.0,
            });
            if let (Ok(last), Some(sokvag)) = (&last, fil.sokvag.to_str()) {
                logg.rad(&rad(sokvag, last));
            }
            self.raknare.filer.fetch_add(1, Relaxed);
            lasta.insert(&*fil.sokvag, last);
        }
        Ok(lasta)
    }

    fn en(
        &self,
        fil: &Fil,
        styrning: &Styrning,
        rakna: bool,
    ) -> Result<Result<Summa, Lasfel>, Stopp> {
        let antal = AtomicU64::new(0);
        let svar = (self.mapp.oppna_forbi_minnet(&fil.sokvag))
            .map_err(Innehallsfel::Las)
            .and_then(|lasare| {
                let foljd = Foljd {
                    lasare,
                    antal: &antal,
                    raknare: rakna.then_some(&self.raknare.last),
                };
                filsumma(foljd, &|| styrning.fortsatt())
            });
        let lasta = antal.load(Relaxed);
        if rakna && lasta < fil.storlek {
            (self.raknare.last).fetch_add(fil.storlek - lasta, Relaxed);
        }
        match svar {
            Ok(summa) if lasta == fil.storlek => Ok(Ok(summa)),
            Ok(_) => Ok(Err(Lasfel::ny(
                "Filen ändrades medan den lästes",
                "The file changed while it was being read",
            ))),
            Err(Innehallsfel::Avbruten) => Err(Stopp::Avbruten),
            Err(Innehallsfel::Las(fel)) => match self.mapp.kontrollera_rot() {
                Ok(()) => Ok(Err(fel)),
                Err(borta) => Err(Stopp::Borta(self.sida, borta)),
            },
        }
    }
}

struct Foljd<'a, L> {
    lasare: L,
    antal: &'a AtomicU64,
    raknare: Option<&'a AtomicU64>,
}

impl<L: std::io::Read> std::io::Read for Foljd<'_, L> {
    fn read(&mut self, buffert: &mut [u8]) -> std::io::Result<usize> {
        let antal = self.lasare.read(buffert)?;
        self.antal.fetch_add(antal as u64, Relaxed);
        if let Some(raknare) = self.raknare {
            raknare.fetch_add(antal as u64, Relaxed);
        }
        Ok(antal)
    }
}

/// Verifierar två mappar i en profil. Ger `None` om användaren avbryter. Då
/// fortsätter nästa verifiering där den här slutade, om inte `borja_om`.
pub fn verifiera(
    profil: &Profil,
    par: usize,
    enheter: &[Enhet],
    lager: &Lager,
    borja_om: bool,
    styrning: &Styrning,
) -> Result<Option<Resultat>, Text> {
    let _vaken = karna::Vaken::ny();
    let mappar = oppna(profil, par, enheter, lager)?;
    let [a, b] = &mappar;
    let urval = profil.par[par].urval();
    let inlasta = las_in_bada(a, b, (&profil.filter(), &urval), &|forlopp| {
        debug_assert!(matches!(forlopp, Forlopp::Laser { .. }));
        styrning.fortsatt()
    });
    let (in_a, in_b) = match inlasta {
        Ok(inlasta) => inlasta,
        Err(Avbrott::Avbruten) => return Ok(None),
        Err(Avbrott::SidanBorta { sida, orsak }) => return Err(borta(sida, &orsak)),
    };
    let nar = lokal_tid(nu()).map(tidpunkt).unwrap_or_default();
    let ny = |sida, mapp, inlasning, raknare| -> Result<_, Text> {
        let namn = Filnamn::ny(mapp)?;
        let redan = match borja_om {
            true => Summor::default(),
            false => Summor::av(&lager.text(&namn.paborjade)?),
        };
        let logg = lager.radlogg(&namn.paborjade, borja_om)?;
        if redan.nar.is_empty() {
            logg.rad(&borjan(&nar));
        }
        let sidan = Sidan {
            sida,
            mapp,
            inlasning,
            forut: Summor::av(&lager.text(&namn.klara)?),
            redan,
            namn,
            raknare,
        };
        sidan.rakna();
        Ok((sidan, logg))
    };
    let (sida_a, logg_a) = ny(Sida::A, a, &in_a, &styrning.raknare[0])?;
    let (sida_b, logg_b) = ny(Sida::B, b, &in_b, &styrning.raknare[1])?;
    // En mekanisk disk blir långsammare av att läsa två filer på en gång.
    let samtidigt = a.volym() != b.volym();
    let _ = styrning.borjade.set((Instant::now(), samtidigt));
    let (lasta_a, lasta_b) = if samtidigt {
        std::thread::scope(|trad| {
            let trad_b = trad.spawn(|| sida_b.las(&logg_b, styrning));
            let lasta_a = sida_a.las(&logg_a, styrning);
            if lasta_a.is_err() {
                styrning.avbryt();
            }
            let lasta_b = match trad_b.join() {
                Ok(lasta_b) => lasta_b,
                Err(panik) => std::panic::resume_unwind(panik),
            };
            (lasta_a, lasta_b)
        })
    } else {
        let lasta_a = sida_a.las(&logg_a, styrning);
        if lasta_a.is_err() {
            styrning.avbryt();
        }
        (lasta_a, sida_b.las(&logg_b, styrning))
    };
    let (lasta_a, lasta_b) = match (lasta_a, lasta_b) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(Stopp::Borta(sida, orsak)), _) | (_, Err(Stopp::Borta(sida, orsak))) => {
            return Err(borta(sida, &orsak))
        }
        _ => return Ok(None),
    };
    // Försvann en sida på slutet går inte resultatet att lita på.
    for (sida, mapp) in [(Sida::A, a), (Sida::B, b)] {
        mapp.kontrollera_rot().map_err(|fel| borta(sida, &fel))?;
    }

    let mut resultat = sammanfatta(&sida_a, &sida_b, &lasta_a, &lasta_b, nar);
    for (nr, (sidan, lasta)) in [(&sida_a, &lasta_a), (&sida_b, &lasta_b)]
        .into_iter()
        .enumerate()
    {
        spara(lager, sidan, lasta, &resultat, nr)?;
    }
    for sidan in [&sida_a, &sida_b] {
        lager.radlogg(&sidan.namn.paborjade, true)?;
    }
    resultat.fynd.truncate(MAX_FYND);
    resultat.mappar = Some(mappar);
    Ok(Some(resultat))
}

fn borta(sida: Sida, orsak: &Lasfel) -> Text {
    Text::av(|s| {
        skriv!(
            s,
            "{} slutade svara, så verifieringen stoppades: {}. Det som är läst är sparat, \
             och nästa verifiering fortsätter därifrån",
            "{} stopped responding, so the verification was stopped: {}. What has been read is \
             saved, and the next verification continues from there",
            rubrik(sida, s),
            orsak.0.pa(s)
        )
    })
}

fn sammanfatta(
    a: &Sidan,
    b: &Sidan,
    lasta_a: &HashMap<&Path, Lasning>,
    lasta_b: &HashMap<&Path, Lasning>,
    nar: String,
) -> Resultat {
    let mut sidor = [Sidsumma::default(); 2];
    let mut fynd = Vec::new();
    let (mut lika, mut skiljer, mut ensamma) = (0, 0, 0);
    let hamta = |sidan: &Sidan, lasta: &HashMap<&Path, Lasning>, fil: &Fil| {
        let summa = lasta.get(&*fil.sokvag)?.as_ref().ok()?.summa;
        Some((summa, sidan.forut(fil)))
    };
    for (nr, (sidan, lasta)) in [(a, lasta_a), (b, lasta_b)].into_iter().enumerate() {
        let summa = &mut sidor[nr];
        for fil in sidan.filer() {
            summa.filer += 1;
            summa.storlek += fil.storlek;
            summa.i_molnet += u64::from(fil.bara_i_molnet);
            if let Some((nu, forut)) = hamta(sidan, lasta, fil) {
                summa.som_forut += u64::from(forut == Some(nu));
            }
            if let Some(Err(fel)) = lasta.get(&*fil.sokvag) {
                let mut filer = [None, None];
                filer[nr] = Some((fil.clone(), None));
                fynd.push(Fynd {
                    slag: Slag::Olast,
                    sidor: [nr == 0, nr == 1],
                    finns: [nr == 0, nr == 1],
                    sokvag: fil.sokvag.display().to_string(),
                    vad: fel.0.clone(),
                    filer,
                });
            }
        }
        for olast in sidan.inlasning.olasta.values() {
            if let Orsak::Fel(fel) = &olast.orsak {
                fynd.push(Fynd {
                    slag: Slag::Olast,
                    sidor: [nr == 0, nr == 1],
                    finns: [nr == 0, nr == 1],
                    sokvag: olast.sokvag.display().to_string(),
                    vad: fel.0.clone(),
                    filer: [None, None],
                });
            }
        }
    }
    let nycklar: BTreeSet<_> = (a.inlasning.filer.keys())
        .chain(b.inlasning.filer.keys())
        .collect();
    for nyckel in nycklar {
        let pa = |sidan: &Sidan| {
            sidan
                .inlasning
                .filer
                .get(nyckel)
                .cloned()
                .unwrap_or_default()
        };
        let (pa_a, pa_b) = (pa(a), pa(b));
        // Namn som bara skiljer i stora och små bokstäver går inte att para ihop.
        let par = match (&pa_a[..], &pa_b[..]) {
            ([x], [y]) => vec![(Some(x), Some(y))],
            _ => (pa_a.iter().map(|x| (Some(x), None)))
                .chain(pa_b.iter().map(|y| (None, Some(y))))
                .collect(),
        };
        for (x, y) in par {
            let lasta = [
                x.and_then(|x| hamta(a, lasta_a, x)),
                y.and_then(|y| hamta(b, lasta_b, y)),
            ];
            let andrad = lasta.map(|last| last.is_some_and(|(nu, f)| f.is_some_and(|f| f != nu)));
            let summor = lasta.map(|last| last.map(|(nu, _)| nu));
            let svar = match (x.zip(y), summor) {
                (Some(_), [Some(i_a), Some(i_b)]) if i_a == i_b => {
                    lika += 1;
                    // Är den andra sidan oförändrad har filen blivit hel igen.
                    (andrad == [true; 2]).then(|| (Slag::Skadad, andrad, lika_andrade()))
                }
                (Some((x, y)), [Some(_), Some(_)]) => {
                    if andrad != [false; 2] {
                        Some((Slag::Skadad, andrad, skadad(andrad, true)))
                    } else if ser_likadana_ut(x, y) {
                        Some((Slag::Olika, [true; 2], olika()))
                    } else {
                        skiljer += 1;
                        None
                    }
                }
                (par, _) => {
                    ensamma += u64::from(par.is_none());
                    (andrad != [false; 2])
                        .then(|| (Slag::Skadad, andrad, skadad(andrad, par.is_some())))
                }
            };
            if let Some((slag, sidor, vad)) = svar {
                let [nu_a, nu_b] = summor;
                fynd.push(Fynd {
                    slag,
                    sidor,
                    finns: [x.is_some(), y.is_some()],
                    sokvag: (x.or(y)).map_or(String::new(), |f| f.sokvag.display().to_string()),
                    vad,
                    filer: [x.map(|x| (x.clone(), nu_a)), y.map(|y| (y.clone(), nu_b))],
                });
            }
        }
    }
    fynd.sort_by(|x, y| (x.slag as u8, &x.sokvag).cmp(&(y.slag as u8, &y.sokvag)));
    Resultat {
        nar,
        sidor,
        lika,
        skiljer,
        ensamma,
        antal_fynd: fynd.len(),
        fynd,
        mappar: None,
    }
}

fn skadad(andrad: [bool; 2], par: bool) -> Text {
    match andrad {
        [true, true] => Text::ny(
            "Innehållet har ändrats på båda sidor sedan förra verifieringen, och på olika sätt. \
             Storlek och ändringstid är desamma",
            "The content has changed on both sides since the last verification, in different \
             ways. The size and the modified time are the same",
        ),
        _ if par => Text::ny(
            "Innehållet har ändrats sedan förra verifieringen, men inte storlek och \
             ändringstid. Filen på den andra sidan har ett annat innehåll",
            "The content has changed since the last verification, but not the size and the \
             modified time. The file on the other side has different content",
        ),
        _ => Text::ny(
            "Innehållet har ändrats sedan förra verifieringen, men inte storlek och \
             ändringstid. Det finns ingen kopia på den andra sidan",
            "The content has changed since the last verification, but not the size and the \
             modified time. There is no copy on the other side",
        ),
    }
}

fn lika_andrade() -> Text {
    Text::ny(
        "Innehållet har ändrats på samma sätt på båda sidor, men inte storlek och ändringstid. \
         Det tyder på att ett program har ändrat filen",
        "The content has changed in the same way on both sides, but not the size and the \
         modified time. This suggests that a program changed the file",
    )
}

fn olika() -> Text {
    Text::ny(
        "Filerna har samma storlek och ändringstid, men olika innehåll. Det går inte att säga \
         vilken som är rätt. Titta på båda",
        "The files have the same size and modified time, but different content. It is not \
         possible to say which is right. Look at both",
    )
}

/// Sparar summorna till nästa gång. En fil som kan vara skadad behåller den
/// gamla summan, så att varningen kommer igen tills den är åtgärdad.
fn spara(
    lager: &Lager,
    sidan: &Sidan,
    lasta: &HashMap<&Path, Lasning>,
    resultat: &Resultat,
    nr: usize,
) -> Result<(), Text> {
    let mut misstankta = Summor {
        nar: resultat.nar.clone(),
        ..Summor::default()
    };
    let mut behall = BTreeSet::new();
    for fynd in resultat.fynd.iter().filter(|fynd| fynd.sidor[nr]) {
        let Some((sokvag, last)) = fynd.last(nr) else {
            continue;
        };
        if fynd.slag == Slag::Skadad {
            behall.insert(sokvag);
        }
        misstankta.filer.insert(sokvag.to_owned(), last);
    }
    let mut klara = Summor {
        nar: resultat.nar.clone(),
        filer: sidan.forut.filer.clone(),
    };
    for (sokvag, last) in lasta {
        if let (Some(sokvag), Ok(last)) = (sokvag.to_str(), last) {
            if !behall.contains(sokvag) {
                klara.filer.insert(sokvag.to_owned(), *last);
            }
        }
    }
    lager.skriv_text(&sidan.namn.misstankta, &misstankta.text())?;
    lager.skriv_text(&sidan.namn.klara, &klara.text())
}

impl Fynd {
    /// Filen på en sida, och vad som lästes ur den.
    fn last(&self, nr: usize) -> Option<(&str, Last)> {
        let (fil, summa) = self.filer[nr].as_ref()?;
        let last = Last {
            summa: (*summa)?,
            storlek: fil.storlek,
            tid: fil.andrad.0,
        };
        Some((fil.sokvag.to_str()?, last))
    }
}

impl Resultat {
    fn hitta(&self, nr: usize) -> Result<(&Fynd, &[Diskkalla; 2]), Text> {
        (self.fynd.get(nr).zip(self.mappar.as_ref())).ok_or_else(|| {
            Text::ny(
                "Filen finns inte i resultatet",
                "The file is not in the result",
            )
        })
    }

    /// Filen är som den ska. Nästa verifiering utgår från innehållet den har nu.
    pub fn godkann(&self, lager: &Lager, nr: usize) -> Result<(), Text> {
        let (fynd, mappar) = self.hitta(nr)?;
        for (nr, mapp) in mappar.iter().enumerate() {
            let Some((sokvag, last)) = fynd.last(nr).filter(|_| fynd.sidor[nr]) else {
                continue;
            };
            let namn = Filnamn::ny(mapp)?;
            let mut klara = Summor::av(&lager.text(&namn.klara)?);
            klara.filer.insert(sokvag.to_owned(), last);
            lager.skriv_text(&namn.klara, &klara.text())?;
            let mut misstankta = Summor::av(&lager.text(&namn.misstankta)?);
            misstankta.filer.remove(sokvag);
            lager.skriv_text(&namn.misstankta, &misstankta.text())?;
        }
        Ok(())
    }

    pub fn visa_i_utforskaren(&self, nr: usize, b: bool) -> Result<(), Text> {
        let (fynd, mappar) = self.hitta(nr)?;
        let mapp = &mappar[usize::from(b)];
        let fil = match &fynd.filer[usize::from(b)] {
            Some((fil, _)) => &fil.sokvag,
            None => Path::new(&fynd.sokvag),
        };
        mapp.kontrollera_rot().map_err(|fel| fel.0)?;
        karna::visa_i_utforskaren(&mapp.vanlig_sokvag(fil)).map_err(|fel| {
            Text::av(|s| {
                skriv!(
                    s,
                    "Utforskaren kunde inte visa filen: {fel}",
                    "File Explorer could not show the file: {fel}"
                )
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use karna::kalla::Tid;

    use super::*;

    #[test]
    fn en_halv_rad_raknas_inte() {
        let last = Last {
            summa: [7; 32],
            storlek: 12,
            tid: Tid::SEKUND,
        };
        let hel = rad(r"Öland\a.jpg", &last);
        let halv = &hel[..hel.len() - 1];
        let text = format!("{}\n\n{hel}\n{halv}", borjan("2026-12-28 17:00:00"));
        let summor = Summor::av(&text);
        assert_eq!(summor.nar, "2026-12-28 17:00:00");
        assert_eq!(summor.filer.len(), 1);
        assert_eq!(summor.filer[r"Öland\a.jpg"], last);
        assert_eq!(Summor::av(&summor.text()).filer, summor.filer);
    }
}
