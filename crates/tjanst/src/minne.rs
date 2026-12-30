//! Minns hur filerna såg ut när de senast var lika i två mappar, i appens egen
//! mapp. Då går det att skilja en ny fil från en som är raderad på ena sidan,
//! och att se på vilken sida en fil har ändrats.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use karna::compare::{Par, Resultat, Sida};
use karna::inspect::{filsumma, summa_som_text};
use karna::kalla::{namnnyckel, Tid};
use karna::plan::Planpost;
use karna::scan::{mapp_av, Fil, Nyckel};
use karna::text::Text;

use crate::granskning::Version;
use crate::korning::Sammanfattning;
use crate::lager::Lager;
use crate::profil::{Mapp, Mappar, Profil};

/// Först i filen. En fil med något annat läses inte.
const FORMAT: &str = "bildsynk 2";
/// Till och med 0.12.2 fanns bara filernas platser med.
const UTAN_TILLSTAND: &str = "bildsynk 1";
/// Tiden för en kopia kan skilja så mycket. Samma som i jämförelsen.
const TOLERANS: u64 = 2 * Tid::SEKUND;

/// En fil som var lika på båda sidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tillstand {
    storlek: u64,
    /// Ändringstiden i källan och i målet. De kan skilja någon sekund.
    tid: [Tid; 2],
}

impl Tillstand {
    fn ny(par: &Par) -> Self {
        Self {
            storlek: par.a.storlek,
            tid: [par.a.andrad, par.b.andrad],
        }
    }

    /// Om filen på sidan ser ut som då.
    pub fn orord(&self, sida: Sida, nu: &Version) -> bool {
        let tid = self.tid[usize::from(sida == Sida::B)];
        nu.storlek == Some(self.storlek) && nu.tid.is_some_and(|nu| nu.skillnad(tid) <= TOLERANS)
    }
}

/// Vad en jämförelse hittade på varje plats.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sett {
    lika: HashMap<Nyckel, Tillstand>,
    skiljer: HashSet<Nyckel>,
    ensamma: HashSet<Nyckel>,
    mappar: HashSet<Nyckel>,
    ensamma_mappar: HashSet<Nyckel>,
    olasta: HashSet<Nyckel>,
}

/// Samma form som jämförelsen parar ihop filer med.
pub fn nyckel(sokvag: &Path) -> Nyckel {
    let delar: Vec<_> = sokvag.iter().map(namnnyckel).collect();
    delar.join("\\")
}

impl Sett {
    pub(crate) fn ny(resultat: &Resultat) -> Self {
        let mut sett = Self::default();
        let fil = |fil: &Fil| nyckel(&fil.sokvag);
        let lika = resultat.ser_likadana_ut.iter();
        sett.lika = lika.map(|par| (fil(&par.a), Tillstand::ny(par))).collect();
        let skillnader = resultat.skillnader.iter();
        sett.skiljer = skillnader.map(|jamford| fil(&jamford.par.a)).collect();
        // Filerna i en krock har samma nyckel på båda sidor.
        for krock in &resultat.krockar {
            let bada = !krock.a.is_empty() && !krock.b.is_empty();
            let dit = if bada {
                &mut sett.skiljer
            } else {
                &mut sett.ensamma
            };
            dit.extend(krock.a.iter().chain(&krock.b).map(fil));
        }
        let okanda = resultat.okanda.iter().map(|okand| &okand.fil);
        let ensamma = (resultat.bara_pa_a.iter())
            .chain(&resultat.bara_pa_b)
            .chain(okanda);
        sett.ensamma.extend(ensamma.map(fil));
        let mappar = &resultat.mappar;
        sett.mappar = mappar.bada.iter().cloned().collect();
        let ensamma = mappar.bara_pa_a.iter().chain(&mappar.bara_pa_b);
        sett.ensamma_mappar = ensamma.cloned().collect();
        let olasta = resultat.a.olasta.iter().chain(&resultat.b.olasta);
        sett.olasta = olasta.map(|olast| nyckel(&olast.sokvag)).collect();
        sett
    }

    /// Om jämförelsen kan ha missat något på platsen.
    fn olast(&self, nyckel: &str) -> bool {
        let mut del = nyckel;
        while !del.is_empty() {
            if self.olasta.contains(del) {
                return true;
            }
            del = mapp_av(del);
        }
        false
    }
}

/// Filerna och mapparna som har funnits på båda sidor. En av dem som bara finns
/// på den ena sidan är raderad eller flyttad på den andra.
#[derive(Debug)]
pub struct Kanda {
    namn: String,
    /// Tillståndet saknas för en fil som aldrig har varit lika.
    filer: HashMap<Nyckel, Option<Tillstand>>,
    mappar: HashSet<Nyckel>,
    /// Kopior som kan ha blivit gjorda utan att verifieras, till exempel när
    /// användaren stoppade. Nästa jämförelse läser dem.
    overifierade: HashSet<Nyckel>,
}

impl Kanda {
    /// Tomt första gången, och om filen inte går att läsa.
    pub fn las(lager: &Lager, mappar: &Mappar) -> Result<Self, Text> {
        // Mappen som användaren valde. En annan disk med samma bokstav nekas
        // redan när mappen öppnas.
        let vilken = |mapp: &Mapp| {
            let sokvag = nyckel(Path::new(&mapp.sokvag));
            format!("{:?}\t{sokvag}\n", mapp.volym)
        };
        let vad = vilken(&mappar.a) + &vilken(&mappar.b);
        let summa = filsumma(vad.as_bytes(), &|| true)
            .map_err(|_| Text::ny("Minnet kunde inte läsas", "The memory could not be read"))?;
        let mut kanda = Self {
            namn: format!("kanda-{}.txt", &summa_som_text(&summa)[..32]),
            filer: HashMap::new(),
            mappar: HashSet::new(),
            overifierade: HashSet::new(),
        };
        let text = lager.text(&kanda.namn).unwrap_or_default();
        let mut rader = text.lines();
        match rader.next() {
            Some(FORMAT) => rader.for_each(|rad| kanda.las_rad(rad)),
            Some(UTAN_TILLSTAND) => {
                kanda.filer = rader.map(|rad| (rad.to_owned(), None)).collect();
            }
            _ => {}
        }
        Ok(kanda)
    }

    /// Storlek, tid i källan, tid i målet och plats. En mapp har ett m först,
    /// en kopia som inte är verifierad ett o, och en fil utan tillstånd ett
    /// streck.
    fn las_rad(&mut self, rad: &str) {
        if let Some(mapp) = rad.strip_prefix("m\t") {
            self.mappar.insert(mapp.to_owned());
        } else if let Some(fil) = rad.strip_prefix("o\t") {
            self.overifierade.insert(fil.to_owned());
        } else if let Some(fil) = rad.strip_prefix("-\t") {
            self.filer.insert(fil.to_owned(), None);
        } else {
            let mut delar = rad.splitn(4, '\t');
            let mut tal = || delar.next()?.parse().ok();
            if let (Some(storlek), Some(a), Some(b)) = (tal(), tal(), tal()) {
                let tid = [Tid(a), Tid(b)];
                if let Some(fil) = delar.next() {
                    (self.filer).insert(fil.to_owned(), Some(Tillstand { storlek, tid }));
                }
            }
        }
    }

    /// Pekar ut paret av mappar.
    pub fn namn(&self) -> &str {
        &self.namn
    }

    pub fn antal(&self) -> usize {
        self.filer.len()
    }

    pub fn har(&self, sokvag: &Path) -> bool {
        self.filer.contains_key(&nyckel(sokvag))
    }

    /// Hur filen såg ut när den senast var lika på båda sidor.
    pub fn tillstand(&self, sokvag: &Path) -> Option<Tillstand> {
        *self.filer.get(&nyckel(sokvag))?
    }

    pub fn har_mapp(&self, sokvag: &Path) -> bool {
        self.mappar.contains(&nyckel(sokvag))
    }

    pub(crate) fn overifierade(self) -> HashSet<Nyckel> {
        self.overifierade
    }

    /// Filerna ska kopieras. De räknas som overifierade tills motsatsen är
    /// visad, även om strömmen går.
    pub fn ska_kopieras<'a>(
        &mut self,
        lager: &Lager,
        poster: impl IntoIterator<Item = &'a Planpost>,
    ) -> Result<(), Text> {
        let filer = poster.into_iter().filter(|post| !post.mapp);
        (self.overifierade).extend(filer.map(|post| nyckel(Path::new(&post.sokvag))));
        self.spara(lager)
    }

    /// Filerna blev aldrig kopierade.
    pub fn blev_inte<'a>(&mut self, poster: impl IntoIterator<Item = &'a Planpost>) {
        for post in poster {
            self.overifierade.remove(&nyckel(Path::new(&post.sokvag)));
        }
    }

    /// Lägger till det som nyss har kopierats och verifierats.
    pub fn lagg<'a>(
        &mut self,
        lager: &Lager,
        poster: impl IntoIterator<Item = &'a Planpost>,
    ) -> Result<(), Text> {
        for post in poster {
            let plats = Path::new(&post.sokvag);
            let mut mappar = plats.ancestors();
            if !post.mapp {
                mappar.next();
                let tillstand = Tillstand {
                    storlek: post.fil.storlek,
                    tid: [Tid(post.fil.andrad); 2],
                };
                self.overifierade.remove(&nyckel(plats));
                self.filer.insert(nyckel(plats), Some(tillstand));
            }
            let mappar = mappar.filter(|mapp| *mapp != Path::new(""));
            self.mappar.extend(mappar.map(nyckel));
        }
        self.spara(lager)
    }

    /// Filer med samma innehåll men olika tid räknas som lika.
    pub fn lika<'a>(
        &mut self,
        lager: &Lager,
        filer: impl IntoIterator<Item = [&'a Version; 2]>,
    ) -> Result<(), Text> {
        for [a, b] in filer {
            if let (Some(storlek), Some(ta), Some(tb)) = (a.storlek, a.tid, b.tid) {
                let tid = [ta, tb];
                (self.filer).insert(nyckel(&a.plats), Some(Tillstand { storlek, tid }));
            }
        }
        self.spara(lager)
    }

    /// Kopieringar av filerna är ångrade. Pixynk vet då inte längre vilken sida
    /// som är rätt, så ett schema lämnar dem till användaren.
    pub fn osaker<'a>(
        &mut self,
        lager: &Lager,
        platser: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), Text> {
        for plats in platser {
            let nyckel = nyckel(Path::new(plats));
            if !self.mappar.remove(&nyckel) {
                self.filer.insert(nyckel, None);
            }
        }
        self.spara(lager)
    }

    /// Glömmer filer och mappar som har lagts i papperskorgen, eller tillbaka
    /// därifrån. Kommer de tillbaka på en sida är de nya.
    pub fn glom<'a>(
        &mut self,
        lager: &Lager,
        platser: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), Text> {
        for plats in platser {
            let nyckel = nyckel(Path::new(plats));
            self.filer.remove(&nyckel);
            self.mappar.remove(&nyckel);
        }
        self.spara(lager)
    }

    /// Glömmer allt som inte är lika just nu, så att ett schema börjar om.
    /// Sparas inte förrän `spara`.
    pub fn borja_om(&mut self, s: &Sammanfattning) {
        for rad in &s.rader {
            match (&rad.a, &rad.b) {
                (Some(fil), Some(_)) => {
                    self.filer.insert(nyckel(&fil.plats), None);
                }
                (Some(fil), None) | (None, Some(fil)) => {
                    self.filer.remove(&nyckel(&fil.plats));
                }
                (None, None) => {}
            }
        }
        self.mappar.clear();
    }

    pub fn spara(&self, lager: &Lager) -> Result<(), Text> {
        let filer = self.filer.iter().map(|(fil, tillstand)| match tillstand {
            Some(Tillstand {
                storlek,
                tid: [a, b],
            }) => {
                format!("{storlek}\t{}\t{}\t{fil}", a.0, b.0)
            }
            None => format!("-\t{fil}"),
        });
        let mappar = self.mappar.iter().map(|mapp| format!("m\t{mapp}"));
        let overifierade = self.overifierade.iter().map(|fil| format!("o\t{fil}"));
        let mut rader: Vec<String> = filer.chain(mappar).chain(overifierade).collect();
        rader.sort_unstable();
        lager.skriv_text(&self.namn, &format!("{FORMAT}\n{}\n", rader.join("\n")))
    }
}

/// Lär sig av en jämförelse. En fil glöms bara när den är borta från båda
/// sidor, och bara om jämförelsen verkligen letade där. Skiljer den finns
/// tillståndet från när den var lika kvar. `lasta` är de overifierade kopiorna
/// som jämförelsen läste.
pub(crate) fn uppdatera(
    lager: &Lager,
    profil: &Profil,
    mappar: &Mappar,
    sett: Sett,
    lasta: &HashSet<Nyckel>,
) -> Result<(), Text> {
    let mut kanda = Kanda::las(lager, mappar)?;
    let (filter, urval) = (profil.filter(), mappar.urval());
    let dold = |nyckel: &str| nyckel.split('\\').any(|del| filter.doljer(del).is_some());
    let fore = (
        kanda.filer.clone(),
        kanda.mappar.clone(),
        kanda.overifierade.clone(),
    );
    kanda.overifierade.retain(|nyckel| {
        !lasta.contains(nyckel)
            || sett.skiljer.contains(nyckel)
            || !urval.vald(mapp_av(nyckel))
            || dold(nyckel)
            || sett.olast(nyckel)
    });
    kanda.filer.retain(|nyckel, _| {
        sett.skiljer.contains(nyckel)
            || sett.ensamma.contains(nyckel)
            || !urval.vald(mapp_av(nyckel))
            || dold(nyckel)
            || sett.olast(nyckel)
    });
    kanda.mappar.retain(|nyckel| {
        sett.ensamma_mappar.contains(nyckel)
            || !urval.vald(nyckel)
            || dold(nyckel)
            || sett.olast(nyckel)
    });
    for fil in &sett.skiljer {
        kanda.filer.entry(fil.clone()).or_default();
    }
    (kanda.filer).extend(sett.lika.into_iter().map(|(fil, t)| (fil, Some(t))));
    kanda.mappar.extend(sett.mappar);
    if (&fore.0, &fore.1, &fore.2) != (&kanda.filer, &kanda.mappar, &kanda.overifierade) {
        kanda.spara(lager)?;
    }
    Ok(())
}

/// Hur många av de kända filerna som bara finns på den andra sidan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Borta {
    pub i_kallan: usize,
    pub i_malet: usize,
    pub av: usize,
}

impl Borta {
    pub fn storst(&self) -> (Sida, usize) {
        if self.i_kallan > self.i_malet {
            (Sida::A, self.i_kallan)
        } else {
            (Sida::B, self.i_malet)
        }
    }
}
