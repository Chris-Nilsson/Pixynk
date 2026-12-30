//! Jämför alla par i en profil, med förlopp och Avbryt.

use std::collections::HashSet;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use karna::bild::{visningsbild, Radatalasare};
use karna::compare::{
    jamfor, Avbrott, Forlopp, Par, Resultat, Sida, Sidinfo, Skillnad, Summinne, Villkor,
};
use karna::exiftool::Exiftool;
use karna::filter::Filter;
use karna::inspect::Summa;
use karna::kalla::{Diskkalla, Kalla, Lasfel, Overlapp, Post, Tid};
use karna::scan::{mapp_av, Fil, Orsak};
use karna::skriv;
use karna::text::{Sprak, Text};
use karna::urval::Urval;
use karna::volym::Enhet;
use serde::{Deserialize, Serialize};

use crate::granskning::{likarad, rader, samling, Lika, Rad, Version};
use crate::lager::{Lager, Paborjad};
use crate::mappval;
use crate::minne::{self, nyckel, Kanda, Sett};
use crate::profil::{Mapp, Mappar, Profil};
use crate::verifiering::Misstankta;

/// Så många filer räknas upp i varje lista. Antalet visas alltid.
const MAX_LISTA: usize = 100;

/// Sekunder mellan 1601, som Windows räknar från, och 1970.
const TILL_1970: u64 = 11_644_473_600;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Lage {
    /// Vilket par som jämförs, räknat från 1.
    pub par: usize,
    pub antal_par: usize,
    pub text: Text,
    /// Hur långt jämförelsen av filer har kommit, i tusendelar.
    pub andel: Option<u32>,
}

/// Delas mellan jämförelsen och fönstret.
#[derive(Default)]
pub struct Styrning {
    avbryt: AtomicBool,
    lage: Mutex<Lage>,
    /// Jämförelsen fortsätter en pausad kopiering. Det som läses är då
    /// kopiorna från före pausen.
    efter_paus: AtomicBool,
}

impl Styrning {
    pub fn avbryt(&self) {
        self.avbryt.store(true, Ordering::Relaxed);
    }

    pub fn lage(&self) -> Lage {
        self.lage
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn visa(&self, lage: Lage) {
        *self.lage.lock().unwrap_or_else(PoisonError::into_inner) = lage;
    }

    /// Jämförelsen verifierar kopiorna från före en paus, och säger det.
    pub fn efter_paus(&self) {
        self.efter_paus.store(true, Ordering::Relaxed);
    }

    /// Visar vad som händer efter jämförelsen.
    pub fn visa_text(&self, text: Text) {
        let mut lage = self.lage();
        (lage.text, lage.andel) = (text, None);
        self.visa(lage);
    }

    fn avbruten(&self) -> bool {
        self.avbryt.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Serialize)]
pub struct Parresultat {
    pub varningar: Vec<Text>,
    pub utfall: Utfall,
    /// Mapparna som jämfördes. Fönstret får bara veta radnummer, så det kan
    /// inte be om andra filer än dem i resultatet.
    #[serde(skip)]
    pub mappar: Option<(Diskkalla, Diskkalla)>,
}

/// Ett färdigt resultat, som finns kvar tills nästa jämförelse.
pub struct Svar {
    pub profil: Profil,
    pub par: Vec<Parresultat>,
}

/// Pekar ut en fil i resultatet.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Plats {
    pub par: usize,
    pub rad: usize,
    /// Om filen ligger i målet.
    pub b: bool,
}

impl Svar {
    pub fn json(&self) -> Result<String, Text> {
        serde_json::to_string(&self.par).map_err(|fel| Text::lika(&fel.to_string()))
    }

    /// Filerna som ser likadana ut i ett par.
    pub fn lika(&self, par: usize) -> Vec<Lika> {
        match self.par.get(par).map(|par| &par.utfall) {
            Some(Utfall::Klar(s)) => s.lika.iter().map(Lika::ny).collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn fil(&self, plats: Plats) -> Result<(&Diskkalla, Version), Text> {
        let hitta = || {
            let par = self.par.get(plats.par)?;
            let Utfall::Klar(s) = &par.utfall else {
                return None;
            };
            let rad = s.rad(plats.rad)?;
            let (a, b) = par.mappar.as_ref()?;
            Some(if plats.b { (b, rad.b?) } else { (a, rad.a?) })
        };
        hitta().ok_or_else(|| {
            Text::ny(
                "Filen finns inte i resultatet",
                "The file is not in the result",
            )
        })
    }

    /// Bilden som fönstret ska visa. Tom om filen inte innehåller någon.
    /// Bilder som måste avkodas görs högst `hojd` bildpunkter höga.
    pub fn bild(
        &self,
        plats: Plats,
        hojd: u32,
        exiftool: Option<&Exiftool>,
    ) -> Result<Vec<u8>, Text> {
        let (kalla, version) = self.fil(plats)?;
        if version.bara_i_molnet {
            return Ok(Vec::new());
        }
        // En annan disk kan ha fått samma bokstav sedan jämförelsen.
        kalla
            .kontrollera_rot()
            .and_then(|()| visningsbild(kalla, &version.plats, hojd, exiftool))
            .map(Option::unwrap_or_default)
            .map_err(|fel| fel.0)
    }

    pub fn visa_i_utforskaren(&self, plats: Plats) -> Result<(), Text> {
        let (kalla, version) = self.fil(plats)?;
        kalla.kontrollera_rot().map_err(|fel| fel.0)?;
        karna::visa_i_utforskaren(&kalla.vanlig_sokvag(&version.plats)).map_err(|fel| {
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Utfall {
    Klar(Box<Sammanfattning>),
    /// Paret gick inte att jämföra. Ingenting får sägas om filerna.
    GickInte(Text),
    Avbruten,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sammanfattning {
    pub ser_likadana_ut: usize,
    pub bara_datum: usize,
    pub bara_bildinformation: usize,
    pub innehall: usize,
    pub okand_bilddata: usize,
    pub kunde_inte_lasas: usize,
    pub bara_pa_a: usize,
    pub bara_pa_b: usize,
    /// Mappar utan filer som bara finns på den ena sidan. Räknas inte som filer.
    pub tomma_pa_a: usize,
    pub tomma_pa_b: usize,
    pub krockar: usize,
    pub okanda: usize,
    pub rader: Vec<Rad>,
    /// Filerna som ser likadana ut. Fönstret hämtar dem först när de ska
    /// visas, eftersom de kan vara väldigt många.
    #[serde(skip)]
    pub lika: Vec<Par>,
    pub samlingar: Vec<Mappsumma>,
    /// Hur mycket data som varje kategori omfattar.
    pub mangder: Mangder,
    pub a: Sidsumma,
    pub b: Sidsumma,
    /// Kopior från en körning som avbröts, som nu är lästa och lika.
    #[serde(skip)]
    pub verifierade: Vec<String>,
    /// Till minnet av vilka filer som har funnits på båda sidor.
    #[serde(skip)]
    sett: Sett,
}

impl Sammanfattning {
    /// En rad i resultatet. Filerna som ser likadana ut kommer efter de andra.
    pub fn rad(&self, nr: usize) -> Option<Rad> {
        match nr.checked_sub(self.rader.len()) {
            None => self.rader.get(nr).cloned(),
            Some(nr) => self.lika.get(nr).map(likarad),
        }
    }
}

/// Byte i källan och i målet. En fil som finns på båda sidor räknas med hela
/// sin storlek på varje sida.
pub type Mangd = [u64; 2];

/// Tillsammans med filerna som ser likadana ut blir det alla lästa filer.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Mangder {
    pub bara_datum: Mangd,
    pub bara_bildinformation: Mangd,
    pub innehall: Mangd,
    pub okand_bilddata: Mangd,
    pub kunde_inte_lasas: Mangd,
    pub bara_pa_a: Mangd,
    pub bara_pa_b: Mangd,
    pub krockar: Mangd,
    pub okanda: Mangd,
}

/// En mapp med många filer som bara finns på den ena sidan.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Mappsumma {
    pub b: bool,
    pub mapp: String,
    pub antal: usize,
    pub storlek: u64,
    /// Om hela mappen saknas på den andra sidan.
    pub mappen_saknas: bool,
    /// Samma sak som en mening, till rapporten.
    #[serde(skip)]
    pub text: Text,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sidsumma {
    pub antal: u64,
    pub storlek: u64,
    pub bortvalda: u64,
    pub dolda: Vec<Dolt>,
    pub antal_olasta: usize,
    pub olasta: Vec<Olast>,
    /// Filer som är ändrade före 1980 eller i framtiden.
    pub antal_orimlig_tid: usize,
    pub orimlig_tid: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Dolt {
    pub monster: String,
    pub filer: u64,
    pub mappar: u64,
    /// De första filerna. `filer` är hela antalet.
    pub namn: Vec<String>,
    pub ofullstandigt: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Olast {
    pub sokvag: String,
    pub orsak: Text,
}

/// Jämför paren i tur och ordning. Ett par som inte går att läsa stoppar inte
/// de andra.
pub fn kor(
    profil: &Profil,
    enheter: &[Enhet],
    lager: &Lager,
    exiftool: Option<&Exiftool>,
    styrning: &Styrning,
) -> Vec<Parresultat> {
    kor_valda(profil, None, enheter, lager, exiftool, styrning)
}

/// Som `kor`, men tittar bara på vissa filer och tomma mappar i varje par, om
/// `platser` finns.
pub fn kor_valda(
    profil: &Profil,
    platser: Option<&[Vec<String>]>,
    enheter: &[Enhet],
    lager: &Lager,
    exiftool: Option<&Exiftool>,
    styrning: &Styrning,
) -> Vec<Parresultat> {
    let platser: Option<Vec<Platser>> =
        platser.map(|alla| alla.iter().map(|valda| Platser::ny(valda)).collect());
    let antal_par = profil.par.len();
    let mut resultat = Vec::new();
    // Hela arkivet kan ta en natt.
    let _vaken = karna::Vaken::ny();
    let mut paborjad = None;
    for (i, par) in profil.par.iter().enumerate() {
        let visa = |text: Text, andel: Option<u32>| {
            styrning.visa(Lage {
                par: i + 1,
                antal_par,
                text,
                andel,
            });
        };
        let klocka = Klocka::default();
        visa(Text::ny("Öppnar mapparna", "Opening the folders"), None);
        let mut varningar = Vec::new();
        let mut mappar = None;
        let utfall = if styrning.avbruten() {
            Utfall::Avbruten
        } else {
            let oppnade = oppna_par(par, enheter, lager, &mut varningar);
            match oppnade {
                Ok(sidor) => {
                    let misstankta = Misstankta::las(lager, &sidor.0, &sidor.1);
                    // Öppnas först när det är kontrollerat att appens mapp
                    // inte ligger i en mapp som jämförs.
                    let paborjad = paborjad.get_or_insert_with(|| lager.paborjad()).as_ref();
                    kor_par(
                        profil,
                        par,
                        mappar.insert(sidor),
                        platser.as_ref().map(|alla| alla.get(i)),
                        (lager, paborjad, &misstankta),
                        exiftool,
                        (&mut varningar, &|forlopp| {
                            let efter_paus = styrning.efter_paus.load(Ordering::Relaxed);
                            let text = beskriv(&forlopp, klocka.kvar(&forlopp), efter_paus);
                            visa(text, andel(&forlopp));
                            !styrning.avbruten()
                        }),
                    )
                }
                Err(fel) => Utfall::GickInte(fel),
            }
        };
        resultat.push(Parresultat {
            varningar,
            utfall,
            mappar,
        });
    }
    let klar = |par: &Parresultat| matches!(par.utfall, Utfall::Klar(_));
    // Några få filer säger inget om en jämförelse som avbröts förut.
    let allt_klart = platser.is_none() && resultat.iter().all(klar);
    if let Some(paborjad) = paborjad.flatten().filter(|_| allt_klart) {
        paborjad.klar();
    }
    resultat
}

/// Minns kontrollsummorna för ett par. Nyckeln innehåller allt som gör att en
/// fil kan ha ändrats: disk, sökväg, storlek och tid.
struct Parminne<'a> {
    paborjad: &'a Paborjad,
    misstankta: &'a Misstankta,
    a: &'a Diskkalla,
    b: &'a Diskkalla,
}

impl Parminne<'_> {
    fn nyckel(&self, sida: Sida, fil: &Fil) -> Option<String> {
        let kalla = match sida {
            Sida::A => self.a,
            Sida::B => self.b,
        };
        let sokvag = kalla.vanlig_sokvag(&fil.sokvag);
        let sokvag = sokvag.to_str()?;
        let (storlek, tid) = (fil.storlek, fil.andrad.0);
        Some(format!("{:08x}\t{storlek}\t{tid}\t{sokvag}", kalla.volym()))
    }
}

impl Summinne for Parminne<'_> {
    fn hamta(&self, sida: Sida, fil: &Fil) -> Option<Summa> {
        if self.misstankta.galler(sida, fil) {
            return None;
        }
        self.paborjad.hamta(&self.nyckel(sida, fil)?)
    }

    fn spara(&self, sida: Sida, fil: &Fil, summa: &Summa) {
        if let Some(nyckel) = self.nyckel(sida, fil) {
            self.paborjad.spara(&nyckel, summa);
        }
    }
}

pub(crate) fn oppna_par(
    par: &Mappar,
    enheter: &[Enhet],
    lager: &Lager,
    varningar: &mut Vec<Text>,
) -> Result<(Diskkalla, Diskkalla), Text> {
    let mut oppna = |sida: Sida, mapp: &Mapp| -> Result<Diskkalla, Text> {
        let kalla = oppna(mapp, enheter, varningar)
            .map_err(|fel| Text::av(|s| format!("{}: {}", rubrik(sida, s), fel.pa(s))))?;
        lager.kontrollera(&kalla)?;
        Ok(kalla)
    };
    match (oppna(Sida::A, &par.a), oppna(Sida::B, &par.b)) {
        (Ok(a), Ok(b)) => Ok((a, b)),
        (Err(a), Err(b)) => Err(Text::av(|s| format!("{}. {}", a.pa(s), b.pa(s)))),
        (Err(fel), _) | (_, Err(fel)) => Err(fel),
    }
}

/// Några filer och tomma mappar, i samma form som jämförelsen parar ihop dem.
#[derive(Default)]
struct Platser {
    valda: HashSet<String>,
    /// Mapparna på vägen till dem.
    ovanfor: HashSet<String>,
}

impl Platser {
    fn ny(platser: &[String]) -> Self {
        let mut ut = Self::default();
        for plats in platser {
            let nyckel = nyckel(Path::new(plats));
            let mut mapp = mapp_av(&nyckel);
            while !mapp.is_empty() && ut.ovanfor.insert(mapp.to_owned()) {
                mapp = mapp_av(mapp);
            }
            ut.valda.insert(nyckel);
        }
        ut
    }

    fn vald(&self, plats: &Path) -> bool {
        self.valda.contains(&nyckel(plats))
    }
}

/// En sida där bara vissa platser syns.
struct Bara<'a> {
    kalla: &'a Diskkalla,
    platser: &'a Platser,
}

impl Kalla for Bara<'_> {
    fn kontrollera_rot(&self) -> Result<(), Lasfel> {
        self.kalla.kontrollera_rot()
    }

    fn lista(&self, mapp: &Path) -> Result<Vec<Post>, Lasfel> {
        let mut poster = self.kalla.lista(mapp)?;
        // En vald mapp visas som den är, så att den inte ser tom ut när den
        // har fått filer.
        if mapp == Path::new("") || !mapp.ancestors().any(|mapp| self.platser.vald(mapp)) {
            poster.retain(|post| {
                let nyckel = nyckel(&mapp.join(&post.namn));
                self.platser.valda.contains(&nyckel) || self.platser.ovanfor.contains(&nyckel)
            });
        }
        Ok(poster)
    }

    fn oppna(&self, fil: &Path) -> Result<Box<dyn Read + '_>, Lasfel> {
        self.kalla.oppna(fil)
    }
}

/// Jämför en fil i papperskorgen med den som ersatte den. Inget annat i
/// mapparna läses.
pub fn versioner([gammal, ny]: [&Path; 2], exiftool: Option<&Exiftool>) -> Result<Svar, Text> {
    let borta = || {
        Text::ny(
            "Den gamla filen ligger inte kvar i papperskorgen, eller så är den nya borta",
            "The old file is no longer in the recycle bin, or the new one is gone",
        )
    };
    if !gammal.is_file() || !ny.is_file() {
        return Err(borta());
    }
    let namn = ny.file_name().ok_or_else(borta)?;
    let oppna = |fil: &Path| {
        let mapp = Diskkalla::ny(fil.parent().ok_or_else(borta)?);
        mapp.map_err(|fel| fel.0)
    };
    let (a, b) = (oppna(gammal)?, oppna(ny)?);
    let platser = Platser::ny(&[namn.to_string_lossy().into_owned()]);
    let (filter, urval) = (Filter::ny([]), Urval::default());
    let villkor = Villkor {
        filter: &filter,
        urval: &urval,
        radata: exiftool.map(|e| e as &dyn Radatalasare),
        nu: nu(),
        olika_diskar: a.volym() != b.volym(),
        minne: None,
        misstankt: Some(&|_, _| true),
    };
    let sida = |kalla| Bara {
        kalla,
        platser: &platser,
    };
    let resultat = jamfor(&sida(&a), &sida(&b), &villkor, &|_| true).map_err(|_| borta())?;
    Ok(Svar {
        profil: Profil::ny(),
        par: vec![Parresultat {
            varningar: Vec::new(),
            utfall: Utfall::Klar(Box::new(sammanfatta(resultat))),
            mappar: Some((a, b)),
        }],
    })
}

fn kor_par(
    profil: &Profil,
    par: &Mappar,
    (a, b): &(Diskkalla, Diskkalla),
    platser: Option<Option<&Platser>>,
    (lager, paborjad, misstankta): (&Lager, Option<&Paborjad>, &Misstankta),
    exiftool: Option<&Exiftool>,
    (varningar, fortsatt): (&mut Vec<Text>, &(dyn Fn(Forlopp) -> bool + Sync)),
) -> Utfall {
    match a.overlapp(b) {
        Overlapp::Inget => {}
        Overlapp::SammaMapp => varningar.push(Text::ny(
            "Samma mapp är vald som både källa och mål.",
            "The same folder is selected as both Source and Target.",
        )),
        Overlapp::Inuti => {
            varningar.push(Text::ny(
                "Den ena mappen ligger inuti den andra.",
                "One of the folders is inside the other.",
            ));
        }
    }
    let minne = paborjad.map(|paborjad| Parminne {
        paborjad,
        misstankta,
        a,
        b,
    });
    if !misstankta.tom() {
        varningar.push(Text::ny(
            "Den senaste verifieringen varnade för några filer. De är jämförda på innehållet.",
            "The latest verification warned about some files. Their content has been compared.",
        ));
    }
    let overifierade = Kanda::las(lager, par).map_or_else(|_| HashSet::new(), Kanda::overifierade);
    let misstankt = |sida: Sida, fil: &Fil| {
        misstankta.galler(sida, fil)
            || (!overifierade.is_empty() && overifierade.contains(&nyckel(&fil.sokvag)))
    };
    let villkor = Villkor {
        filter: &profil.filter(),
        urval: &par.urval(),
        radata: exiftool.map(|e| e as &dyn Radatalasare),
        nu: nu(),
        olika_diskar: a.volym() != b.volym(),
        minne: minne.as_ref().map(|m| m as &dyn Summinne),
        misstankt: (!misstankta.tom() || !overifierade.is_empty()).then_some(&misstankt),
    };
    let tomt = Platser::default();
    let platser = platser.map(|platser| platser.unwrap_or(&tomt));
    let svar = match platser {
        Some(platser) => {
            let sida = |kalla| Bara { kalla, platser };
            jamfor(&sida(a), &sida(b), &villkor, fortsatt)
        }
        None => jamfor(a, b, &villkor, fortsatt),
    };
    match svar {
        Ok(mut resultat) => {
            if let Some(platser) = platser {
                // Mappen på vägen till en fil som är borta är inte tom.
                resultat.tomma_pa_a.retain(|mapp| platser.vald(mapp));
                resultat.tomma_pa_b.retain(|mapp| platser.vald(mapp));
                return Utfall::Klar(Box::new(sammanfatta(resultat)));
            }
            for (sida, info) in [(Sida::A, &resultat.a), (Sida::B, &resultat.b)] {
                if info.antal == 0 {
                    varningar.push(Text::av(|s| {
                        skriv!(
                            s,
                            "{}: inga filer hittades. Kontrollera att rätt mapp är vald.",
                            "{}: no files were found. Check that the right folder is selected.",
                            rubrik(sida, s)
                        )
                    }));
                }
            }
            let mut s = sammanfatta(resultat);
            let sett = std::mem::take(&mut s.sett);
            if !overifierade.is_empty() {
                let lasta = s.lika.iter().map(|par| &par.a.sokvag);
                let lasta = lasta.filter(|fil| overifierade.contains(&nyckel(fil)));
                s.verifierade = lasta.map(|fil| fil.display().to_string()).collect();
            }
            if a.overlapp(b) == Overlapp::Inget {
                // Går det inte att spara räknas en raderad fil som ny.
                let _ = minne::uppdatera(lager, profil, par, sett, &overifierade);
            }
            if exiftool.is_none() && s.okand_bilddata > 0 {
                varningar.push(Text::ny(
                    "ExifTool saknas bredvid appen, så RAW-bilder kan inte bedömas. \
                     Packa upp hela mappen som appen kom i.",
                    "ExifTool is missing next to the app, so RAW pictures cannot be assessed. \
                     Extract the whole folder that the app came in.",
                ));
            }
            Utfall::Klar(Box::new(s))
        }
        Err(Avbrott::Avbruten) => Utfall::Avbruten,
        Err(Avbrott::SidanBorta { sida, orsak }) => Utfall::GickInte(Text::av(|s| {
            skriv!(
                s,
                "{} gick inte att läsa: {}",
                "{} could not be read: {}",
                rubrik(sida, s),
                orsak.0.pa(s)
            )
        })),
    }
}

/// Sidans namn först i en rad.
pub fn rubrik(sida: Sida, s: Sprak) -> &'static str {
    match sida {
        Sida::A => s.valj("Källa", "Source"),
        Sida::B => s.valj("Mål", "Target"),
    }
}

pub fn nu() -> Tid {
    let sedan_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Tid((sedan_1970.as_secs() + TILL_1970) * Tid::SEKUND)
}

/// Öppnar en vald mapp, även om disken har bytt bokstav.
pub fn oppna(mapp: &Mapp, enheter: &[Enhet], varningar: &mut Vec<Text>) -> Result<Diskkalla, Text> {
    let (sokvag, meddelande) = mappval::hitta(mapp, enheter)?;
    varningar.extend(meddelande);
    Diskkalla::ny(&sokvag).map_err(|fel| mappval::oppningsfel(&sokvag, &fel))
}

/// Räknar ut hur lång tid som är kvar.
#[derive(Default)]
struct Klocka(OnceLock<Instant>);

impl Klocka {
    /// Minuter, eller `None` medan det är för tidigt att säga.
    fn kvar(&self, forlopp: &Forlopp) -> Option<u64> {
        let Forlopp::Jamfor {
            lasta, att_lasa, ..
        } = *forlopp
        else {
            return None;
        };
        let gatt = self.0.get_or_init(Instant::now).elapsed();
        if gatt < Duration::from_secs(20) || lasta == 0 {
            return None;
        }
        let andel_kvar = att_lasa.saturating_sub(lasta) as f64 / lasta as f64;
        Some((gatt.as_secs_f64() * andel_kvar / 60.0).ceil() as u64)
    }
}

fn andel(forlopp: &Forlopp) -> Option<u32> {
    match *forlopp {
        Forlopp::Jamfor {
            lasta, att_lasa, ..
        } if att_lasa > 0 => Some((lasta as f64 / att_lasa as f64 * 1000.0) as u32),
        _ => None,
    }
}

fn beskriv_kvar(minuter: u64, s: Sprak) -> String {
    match minuter {
        0..=1 => s
            .valj(". Mindre än en minut kvar", ". Less than a minute left")
            .to_owned(),
        2..=90 => skriv!(
            s,
            ". Ungefär {minuter} minuter kvar",
            ". About {minuter} minutes left"
        ),
        _ => {
            let timmar = (minuter + 30) / 60;
            skriv!(
                s,
                ". Ungefär {timmar} timmar kvar",
                ". About {timmar} hours left"
            )
        }
    }
}

/// En mängd byte som i fönstret: "1,4 GB".
struct Storlek(u64);

impl std::fmt::Display for Storlek {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let enheter = ["byte", "KB", "MB", "GB", "TB"];
        let (mut tal, mut i) = (self.0 as f64, 0);
        while tal >= 1024.0 && i < enheter.len() - 1 {
            tal /= 1024.0;
            i += 1;
        }
        let text = match i > 0 && tal < 100.0 {
            true => format!("{tal:.1}"),
            false => format!("{tal:.0}"),
        };
        let text = text.strip_suffix(".0").unwrap_or(&text);
        write!(f, "{} {}", text.replace('.', ","), enheter[i])
    }
}

fn beskriv(forlopp: &Forlopp, kvar: Option<u64>, efter_paus: bool) -> Text {
    Text::av(|s| match forlopp {
        Forlopp::Jamfor {
            klara,
            totalt,
            lasta,
            att_lasa,
            fil,
        } if efter_paus => skriv!(
            s,
            "Verifierar: {} av {totalt} filer, {} av {}{}. Verifieras just nu: {}",
            "Verifying: {} of {totalt} files, {} of {}{}. Verifying now: {}",
            klara + 1,
            Storlek(*lasta),
            Storlek(*att_lasa),
            kvar.map(|minuter| beskriv_kvar(minuter, s))
                .unwrap_or_default(),
            fil.display()
        ),
        Forlopp::Laser { filer } => skriv!(
            s,
            "Läser mapparna: {filer} filer hittills",
            "Reading the folders: {filer} files so far"
        ),
        Forlopp::Jamfor { klara, totalt, .. } => skriv!(
            s,
            "Jämför filer som skiljer sig: {} av {totalt}{}",
            "Comparing files that differ: {} of {totalt}{}",
            klara + 1,
            kvar.map(|minuter| beskriv_kvar(minuter, s))
                .unwrap_or_default()
        ),
    })
}

fn sammanfatta(mut resultat: Resultat) -> Sammanfattning {
    let sett = Sett::ny(&resultat);
    let mut s = Sammanfattning {
        sett,
        ser_likadana_ut: resultat.ser_likadana_ut.len(),
        lika: std::mem::take(&mut resultat.ser_likadana_ut),
        bara_pa_a: resultat.bara_pa_a.len(),
        bara_pa_b: resultat.bara_pa_b.len(),
        tomma_pa_a: resultat.tomma_pa_a.len(),
        tomma_pa_b: resultat.tomma_pa_b.len(),
        krockar: resultat.krockar.len(),
        okanda: resultat.okanda.len(),
        rader: rader(&resultat),
        samlingar: resultat
            .samlingar
            .iter()
            .map(|s| Mappsumma {
                b: s.finns_pa == Sida::B,
                mapp: s.mapp.display().to_string(),
                antal: s.antal,
                storlek: s.storlek,
                mappen_saknas: s.mappen_saknas,
                text: samling(s),
            })
            .collect(),
        mangder: mangder(&resultat),
        a: sidsumma(resultat.a),
        b: sidsumma(resultat.b),
        ..Sammanfattning::default()
    };
    for jamford in &resultat.skillnader {
        *match jamford.skillnad {
            Skillnad::BaraDatum { .. } => &mut s.bara_datum,
            Skillnad::BaraBildinformation => &mut s.bara_bildinformation,
            Skillnad::Innehall { .. } => &mut s.innehall,
            Skillnad::OkandBilddata { .. } => &mut s.okand_bilddata,
            Skillnad::KundeInteLasas { .. } => &mut s.kunde_inte_lasas,
        } += 1;
    }
    s
}

fn mangder(resultat: &Resultat) -> Mangder {
    let summa = |filer: &[Fil]| filer.iter().map(|fil| fil.storlek).sum::<u64>();
    let mut m = Mangder {
        bara_pa_a: [summa(&resultat.bara_pa_a), 0],
        bara_pa_b: [0, summa(&resultat.bara_pa_b)],
        ..Mangder::default()
    };
    let lagg = |mangd: &mut Mangd, a: u64, b: u64| {
        mangd[0] += a;
        mangd[1] += b;
    };
    for jamford in &resultat.skillnader {
        let mangd = match jamford.skillnad {
            Skillnad::BaraDatum { .. } => &mut m.bara_datum,
            Skillnad::BaraBildinformation => &mut m.bara_bildinformation,
            Skillnad::Innehall { .. } => &mut m.innehall,
            Skillnad::OkandBilddata { .. } => &mut m.okand_bilddata,
            Skillnad::KundeInteLasas { .. } => &mut m.kunde_inte_lasas,
        };
        lagg(mangd, jamford.par.a.storlek, jamford.par.b.storlek);
    }
    for krock in &resultat.krockar {
        lagg(&mut m.krockar, summa(&krock.a), summa(&krock.b));
    }
    for okand in &resultat.okanda {
        m.okanda[usize::from(okand.finns_pa == Sida::B)] += okand.fil.storlek;
    }
    m
}

fn sidsumma(info: Sidinfo) -> Sidsumma {
    Sidsumma {
        antal: info.antal,
        storlek: info.storlek,
        bortvalda: info.bortvalda,
        dolda: info
            .dolda
            .into_iter()
            .map(|(monster, mut dolda)| Dolt {
                monster,
                filer: dolda.filer,
                mappar: dolda.mappar,
                namn: {
                    dolda.namn.sort();
                    dolda.namn.iter().map(|n| n.display().to_string()).collect()
                },
                ofullstandigt: dolda.ofullstandigt,
            })
            .collect(),
        antal_orimlig_tid: info.orimlig_tid.len(),
        orimlig_tid: info
            .orimlig_tid
            .iter()
            .take(MAX_LISTA)
            .map(|fil| fil.display().to_string())
            .collect(),
        antal_olasta: info.olasta.len(),
        olasta: info
            .olasta
            .into_iter()
            .take(MAX_LISTA)
            .map(|olast| Olast {
                sokvag: olast.sokvag.display().to_string(),
                orsak: match olast.orsak {
                    Orsak::Fel(fel) => fel.0,
                    Orsak::Lank => Text::ny(
                        "Länk till en annan plats, följs inte",
                        "Link to another place, not followed",
                    ),
                },
            })
            .collect(),
    }
}

#[cfg(test)]
mod prov {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn verifieringen_efter_en_paus_visar_filen() {
        let forlopp = Forlopp::Jamfor {
            klara: 2,
            totalt: 126,
            lasta: 3 << 20,
            att_lasa: 10 << 20,
            fil: PathBuf::from(r"Nikon D2x\_DSC0320.JPG"),
        };
        let text = beskriv(&forlopp, None, true);
        assert_eq!(
            text.pa(Sprak::Sv),
            r"Verifierar: 3 av 126 filer, 3 MB av 10 MB. Verifieras just nu: Nikon D2x\_DSC0320.JPG"
        );
        let vanlig = beskriv(&forlopp, None, false);
        assert!(!vanlig.pa(Sprak::Sv).contains("DSC0320"));
    }
}
