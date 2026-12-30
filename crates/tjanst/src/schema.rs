//! Schemat: när en profil ska köras av sig själv, vilka filer som då får
//! kopieras, och vad som hände senast.
//!
//! Tider är minuter i datorns tidszon, räknade från 1970. Här kopieras inget.
//! Det gör `kopiera`, som jämförelsen inte beror på.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use karna::compare::Sida;
use karna::kalla::Tid;
use karna::plan::Till;
use karna::skriv;
use karna::text::Text;
use serde::{Deserialize, Serialize};

use crate::granskning::{Kategori, Rad, Version};
use crate::korning::{nu, rubrik, Sammanfattning};
use crate::korningar;
use crate::lager::Lager;
use crate::minne::{nyckel, Borta, Kanda};
use crate::planering::{kan_kopieras, Val};

const LAGEN: &str = "schemalage.json";
/// Skrivs av fönstret när en körning ska stoppas, även i ett annat program.
const STOPP: &str = "schemastopp.txt";
/// Upptagen medan ett schema körs, oavsett i vilket program.
const LAS: &str = "schema.las";
/// Hur långt körningen har kommit. Så ser fönstret det även när Windows har
/// startat schemat i ett eget program.
const FORLOPP: &str = "schemaforlopp.json";
/// Filerna från varje schemas senaste körning.
const FILERNA: &str = "schemafiler.json";
/// Så många filer av varje slag sparas.
const MAX_FILER: usize = 1000;

const DYGN: i64 = 24 * 60;

/// Så många raderade filer är aldrig ovanligt.
const FATAL: usize = 200;
/// Är en större del av de kända filerna borta stoppas körningen.
const ANDEL: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Riktning {
    /// Det som är nytt, ändrat eller raderat på den ena sidan förs över till
    /// den andra.
    BadaHall,
    /// Fyller på det som saknas i målet.
    TillMalet,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schema {
    /// Tomt för ett nytt schema.
    #[serde(default)]
    pub id: String,
    /// Får vara tomt. Då visas tiden i stället.
    #[serde(default)]
    pub namn: String,
    /// Ett avstängt schema ligger kvar men körs inte.
    #[serde(default = "ja")]
    pub pa: bool,
    /// Måndag först.
    pub dagar: [bool; 7],
    pub timme: u8,
    pub minut: u8,
    /// Startas av Windows även när Pixynk är stängt.
    pub aven_stangt: bool,
    /// Föra över filer, i stället för att bara jämföra. Gäller bara mappar där
    /// kopiering är tillåten.
    pub kopiera: bool,
    pub riktning: Riktning,
    /// Visa i en notis hur körningen går.
    #[serde(default = "ja")]
    pub notis: bool,
}

fn ja() -> bool {
    true
}

impl Schema {
    pub fn kontrollera(&self) -> Result<(), Text> {
        if self.timme > 23 || self.minut > 59 {
            return Err(Text::ny("Ange en tid", "Enter a time"));
        }
        if !self.dagar.contains(&true) {
            return Err(Text::ny("Välj minst en dag", "Select at least one day"));
        }
        Ok(())
    }

    /// Tiden på ett dygn, om schemat gäller då.
    fn pa(&self, dygn: i64) -> Option<i64> {
        // Den 1 januari 1970 var en torsdag.
        let veckodag = (dygn + 3).rem_euclid(7) as usize;
        let tid = dygn * DYGN + i64::from(self.timme) * 60 + i64::from(self.minut);
        self.dagar[veckodag].then_some(tid)
    }

    /// Den senaste tiden som har varit.
    fn senast(&self, nu: i64) -> Option<i64> {
        let idag = nu.div_euclid(DYGN);
        (idag - 7..=idag)
            .rev()
            .filter_map(|dygn| self.pa(dygn))
            .find(|tid| *tid <= nu)
    }

    /// `None` om schemat är avstängt.
    pub fn nasta(&self, nu: i64) -> Option<i64> {
        if !self.pa {
            return None;
        }
        let idag = nu.div_euclid(DYGN);
        (idag..=idag + 7)
            .filter_map(|dygn| self.pa(dygn))
            .find(|tid| *tid > nu)
    }
}

/// Minuterna nu. `None` om klockan inte går att läsa.
pub fn minuter() -> Option<i64> {
    let tid = karna::lokal_tid(nu())?;
    let dygn = dygn(i64::from(tid.ar), i64::from(tid.manad), i64::from(tid.dag));
    Some(dygn * DYGN + i64::from(tid.timme) * 60 + i64::from(tid.minut))
}

/// Dygn från den 1 januari 1970 i den gregorianska kalendern.
fn dygn(ar: i64, manad: i64, dag: i64) -> i64 {
    // Året räknas från mars, så att skottdagen kommer sist.
    let ar = if manad <= 2 { ar - 1 } else { ar };
    let dag_pa_aret = (153 * ((manad + 9) % 12) + 2) / 5 + dag - 1;
    365 * ar + ar.div_euclid(4) - ar.div_euclid(100) + ar.div_euclid(400) + dag_pa_aret - 719_468
}

/// `2026-12-28 20:00`.
pub fn som_text(minuter: i64) -> String {
    let dygn = minuter.div_euclid(DYGN);
    let av_dygnet = minuter.rem_euclid(DYGN);
    // Howard Hinnants civil_from_days.
    let z = dygn + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dag = doy - (153 * mp + 2) / 5 + 1;
    let manad = if mp < 10 { mp + 3 } else { mp - 9 };
    let ar = yoe + era * 400 + i64::from(manad <= 2);
    format!(
        "{ar:04}-{manad:02}-{dag:02} {:02}:{:02}",
        av_dygnet / 60,
        av_dygnet % 60
    )
}

/// Vad som hände med två mappar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parkorning {
    pub mappar: [String; 2],
    pub lika: usize,
    /// Filer som kopierades och verifierades, och hur många av dem som ersatte
    /// en äldre version.
    pub kopierade: usize,
    #[serde(default)]
    pub ersatta: usize,
    /// Filer som var raderade på den ena sidan och därför lades i papperskorgen
    /// på den andra.
    #[serde(default)]
    pub slangda: usize,
    /// Tomma mappar som skapades, och som togs bort.
    #[serde(default)]
    pub nya_mappar: usize,
    #[serde(default)]
    pub borttagna_mappar: usize,
    pub misslyckade: usize,
    /// Filer som bara finns på den ena sidan och inte är kopierade. De raderade
    /// räknas inte hit.
    pub okopierade: usize,
    /// Filer som är raderade på den ena sidan och väntar på användaren.
    #[serde(default)]
    pub raderade: usize,
    /// Filer som skiljer och väntar på användaren.
    pub vantar: usize,
    /// Varför inget kopierades, eller varför körningen stoppades.
    pub besked: Option<Text>,
    /// Så många filer väntar, eftersom något var ovanligt. Användaren kan välja
    /// att köra ändå.
    #[serde(default)]
    pub sparrade: usize,
    /// Så många av dem är raderade på den ena sidan. Användaren väljer om de ska
    /// kopieras tillbaka eller läggas i papperskorgen på den andra sidan också.
    #[serde(default)]
    pub sparrade_raderade: usize,
    /// Om användaren behöver titta på det som hände.
    pub titta: bool,
    /// Filer som är kopierade men inte verifierade, eftersom användaren stoppade
    /// eller pausade, och hur många av dem som ersatte en äldre version.
    #[serde(default)]
    pub overifierade: usize,
    #[serde(default)]
    pub overifierade_ersatta: usize,
    /// Kopior från en tidigare körning som blev verifierade nu.
    #[serde(default)]
    pub efterat: usize,
    /// Filer som är ändrade sedan pausen, och därför inte är kopierade.
    #[serde(default)]
    pub andrade: usize,
    /// Pekar ut rapporterna över det som är kopierat och lagt i papperskorgen.
    #[serde(default)]
    pub rapporter: Vec<String>,
    /// Till och med 0.12.3 fanns en rapport av varje slag. De ligger i
    /// `rapporter` när körningen är läst.
    #[serde(default, skip_serializing)]
    pub rapport: Option<String>,
    #[serde(default, skip_serializing)]
    pub korgrapport: Option<String>,
    /// Om jämförelsen blev klar.
    #[serde(skip)]
    pub jamford: bool,
}

impl Parkorning {
    /// Om något hände, eller om något väntar på användaren.
    fn nagot(&self) -> bool {
        self.titta
            || !self.rapporter.is_empty()
            || self.nya_mappar
                + self.borttagna_mappar
                + self.misslyckade
                + self.raderade
                + self.vantar
                + self.efterat
                > 0
    }

    /// Lägger till det som hände före en paus.
    pub fn lagg_till(&mut self, fore: Self) {
        if !self.jamford {
            let nu = std::mem::replace(self, fore);
            self.besked = nu.besked;
            self.titta = nu.titta;
            return;
        }
        let efterat = self.efterat.min(fore.overifierade);
        self.efterat = self.efterat - efterat + fore.efterat;
        self.kopierade += fore.kopierade + efterat;
        self.lika = self.lika.saturating_sub(fore.kopierade + efterat);
        self.ersatta += fore.ersatta;
        if efterat == fore.overifierade {
            self.ersatta += fore.overifierade_ersatta;
        }
        self.slangda += fore.slangda;
        self.nya_mappar += fore.nya_mappar;
        self.borttagna_mappar += fore.borttagna_mappar;
        self.andrade += fore.andrade;
        self.rapporter.splice(0..0, fore.rapporter);
    }
}

/// En körning som användaren har pausat, och vad som var kvar av steget.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paus {
    pub nar: String,
    pub steg: Steg,
    /// Vilket par av mappar det gällde, räknat från 1.
    #[serde(default)]
    pub par: usize,
    #[serde(default)]
    pub antal_par: usize,
    /// Det som är kvar av steget.
    pub filer: usize,
    pub byte: u64,
    /// Kopior som inte är verifierade än, om pausen kom medan filer
    /// kopierades.
    #[serde(default)]
    pub att_verifiera: usize,
    #[serde(default)]
    pub verifiera_byte: u64,
    /// Vad användaren svarade innan körningen startade.
    #[serde(default)]
    pub anda: Anda,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Korning {
    /// Pekar ut rapporten över hela körningen.
    #[serde(default)]
    pub id: String,
    pub borjade: String,
    /// Saknas om körningen inte blev klar.
    pub klar: Option<String>,
    #[serde(default)]
    pub pausad: Option<Paus>,
    pub par: Vec<Parkorning>,
}

impl Korning {
    pub fn titta(&self) -> bool {
        self.par.iter().any(|par| par.titta)
    }

    /// Om det finns något att visa i en rapport.
    pub fn nagot(&self) -> bool {
        self.pausad.is_some() || self.par.iter().any(Parkorning::nagot)
    }
}

/// Vad som är sparat om ett schema.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Lage {
    /// Tider till och med den här är körda, eller från innan schemat fanns.
    till: i64,
    korning: Option<Korning>,
    /// Om användaren har fått veta hur körningen gick.
    sedd: bool,
    /// Hur många filer målet hade senast det inte var tomt, för varje mål.
    #[serde(default)]
    i_malet: BTreeMap<String, usize>,
    /// Paren som schemat har fört över filer åt båda håll mellan.
    #[serde(default)]
    synkade: BTreeSet<String>,
}

/// Lägena efter schemats id.
type Lagen = BTreeMap<String, Lage>;

fn las(lager: &Lager) -> Lagen {
    // En skadad fil gör bara att det senaste resultatet inte visas.
    let mut lagen: Lagen = (lager.text(LAGEN).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let korningar = lagen.values_mut().filter_map(|lage| lage.korning.as_mut());
    for par in korningar.flat_map(|korning| &mut korning.par) {
        let gamla = par.rapport.take().into_iter().chain(par.korgrapport.take());
        par.rapporter.extend(gamla);
    }
    lagen
}

fn andra(lager: &Lager, id: &str, gor: impl FnOnce(&mut Lage)) -> Result<(), Text> {
    let mut lagen = las(lager);
    gor(lagen.entry(id.to_owned()).or_default());
    skriv(lager, &lagen)
}

fn skriv(lager: &Lager, lagen: &Lagen) -> Result<(), Text> {
    let text = serde_json::to_string_pretty(lagen).map_err(|e| Text::lika(&e.to_string()))?;
    lager.skriv_text(LAGEN, &text)
}

fn finns_inte() -> Text {
    Text::ny("Schemat finns inte längre", "The schedule no longer exists")
}

/// Sparar ett schema i en profil, och svarar med dess id. Det gäller från nästa
/// tid, även om dagens tid redan har varit.
pub fn spara(lager: &Lager, profil: &str, mut schema: Schema) -> Result<String, Text> {
    schema.kontrollera()?;
    schema.namn = schema.namn.trim().to_owned();
    let id = lager.andra_scheman(|profiler| {
        let finns = |id: &str| {
            let mut alla = profiler.iter().flat_map(|p| &p.scheman);
            alla.any(|s| s.id == id)
        };
        if schema.id.is_empty() {
            let klocka = SystemTime::now().duration_since(UNIX_EPOCH);
            let mut nummer = klocka.map_or(0, |tid| tid.as_millis());
            while finns(&nummer.to_string()) {
                nummer += 1;
            }
            schema.id = nummer.to_string();
        } else if !finns(&schema.id) {
            return Err(finns_inte());
        }
        let id = schema.id.clone();
        // Schemat kan ha fått en annan profil.
        let dess = profiler.iter().position(|p| p.namn == profil);
        let dess = dess.ok_or_else(|| {
            Text::ny("Profilen finns inte längre", "The profile no longer exists")
        })?;
        for (nr, p) in profiler.iter_mut().enumerate() {
            if nr != dess {
                p.scheman.retain(|s| s.id != id);
            }
        }
        let scheman = &mut profiler[dess].scheman;
        match scheman.iter_mut().find(|s| s.id == id) {
            Some(fore) => *fore = schema,
            None => scheman.push(schema),
        }
        Ok(id)
    })?;
    fran_nu(lager, &id)?;
    Ok(id)
}

/// Stänger av ett schema, eller slår på det igen.
pub fn satt_pa(lager: &Lager, id: &str, pa: bool) -> Result<(), Text> {
    lager.andra_scheman(|profiler| {
        let mut alla = profiler.iter_mut().flat_map(|p| &mut p.scheman);
        alla.find(|s| s.id == id).ok_or_else(finns_inte)?.pa = pa;
        Ok(())
    })?;
    fran_nu(lager, id)
}

pub fn radera(lager: &Lager, id: &str) -> Result<(), Text> {
    lager.andra_scheman(|profiler| {
        for profil in profiler {
            profil.scheman.retain(|s| s.id != id);
        }
        Ok(())
    })?;
    let mut lagen = las(lager);
    lagen.remove(id);
    skriv(lager, &lagen)?;
    andra_filer(lager, |filer| {
        filer.remove(id);
    })
}

/// Vad körningen håller på med.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Steg {
    #[default]
    Jamfor,
    Forbereder,
    Kopierar,
    Verifierar,
    /// Lägger filer i papperskorgen.
    Rensar,
}

/// Hur långt en körning har kommit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forlopp {
    pub id: String,
    pub steg: Steg,
    /// Vilket par av mappar det gäller, räknat från 1.
    pub par: usize,
    pub antal_par: usize,
    /// Vad jämförelsen gör, och dess andel i tusendelar.
    pub text: Text,
    pub andel: Option<u32>,
    /// Klara filer och byte i steget, och hur många det ska bli.
    pub filer: usize,
    pub alla_filer: usize,
    pub byte: u64,
    pub alla_byte: u64,
    pub fil: Option<Aktuell>,
    /// Byte per sekund, och sekunder som återstår av steget.
    pub hastighet: Option<u64>,
    pub kvar: Option<u64>,
}

/// Filen som kopieras eller verifieras just nu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aktuell {
    pub sokvag: String,
    pub till: Till,
    pub byte: u64,
    pub storlek: u64,
}

pub fn visa_forlopp(lager: &Lager, forlopp: &Forlopp) -> Result<(), Text> {
    let text = serde_json::to_string(forlopp).map_err(|e| Text::lika(&e.to_string()))?;
    lager.skriv_text(FORLOPP, &text)
}

/// `None` om inget har hunnit sparas än.
pub fn forlopp(lager: &Lager) -> Option<Forlopp> {
    serde_json::from_str(&lager.text(FORLOPP).ok()?).ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slag {
    /// Finns bara på den ena sidan och är inte kopierad.
    Ny,
    Raderad,
    Skiljer,
}

/// En fil som inte är kopierad, med platsen på de sidor där den finns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listfil {
    pub kalla: Option<String>,
    pub mal: Option<String>,
    pub vad: Option<Text>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grupp {
    pub slag: Slag,
    /// Hela antalet. Bara de första filerna finns med.
    pub antal: usize,
    pub filer: Vec<Listfil>,
}

/// Filerna i ett par som inte är lika och inte står i kopieringens rapport.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parfiler {
    pub mappar: [String; 2],
    pub grupper: Vec<Grupp>,
    /// Tomma mappar som togs bort, och sidan de låg på.
    #[serde(default)]
    pub borttagna: Vec<(Till, String)>,
    /// Kopior från en tidigare körning som blev verifierade nu.
    #[serde(default)]
    pub verifierade: Vec<String>,
}

impl Parfiler {
    /// `klara` är raderna som är åtgärdade, och `varfor` säger varför en rad
    /// väntar.
    pub fn ny(
        mappar: [String; 2],
        s: &Sammanfattning,
        varfor: &HashMap<usize, Vantar>,
        klara: &BTreeSet<usize>,
    ) -> Self {
        let mut grupper = [Slag::Raderad, Slag::Skiljer, Slag::Ny].map(|slag| Grupp {
            slag,
            antal: 0,
            filer: Vec::new(),
        });
        for (nr, rad) in s.rader.iter().enumerate() {
            if klara.contains(&nr) {
                continue;
            }
            let varfor = varfor.get(&nr);
            let grupp = &mut grupper[match ensam(rad) {
                Some(_) if varfor.is_some_and(|v| v.raderad) => 0,
                Some(_) => 2,
                None => 1,
            }];
            grupp.antal += 1;
            if grupp.filer.len() < MAX_FILER {
                grupp.filer.push(listfil(rad, varfor));
            }
        }
        Self {
            mappar,
            grupper: grupper.into_iter().filter(|g| g.antal > 0).collect(),
            borttagna: Vec::new(),
            verifierade: s.verifierade.clone(),
        }
    }
}

fn listfil(rad: &Rad, varfor: Option<&Vantar>) -> Listfil {
    Listfil {
        kalla: rad.a.as_ref().map(|fil| fil.sokvag.clone()),
        mal: rad.b.as_ref().map(|fil| fil.sokvag.clone()),
        vad: (varfor.map(|v| v.text.clone()))
            .or_else(|| rad.vad.clone())
            .or_else(|| rad.nekas.clone())
            .or_else(|| rad.mapp.then(|| Text::ny("Tom mapp", "Empty folder"))),
    }
}

type Schemafiler = BTreeMap<String, Vec<Parfiler>>;

fn alla_filer(lager: &Lager) -> Schemafiler {
    (lager.text(FILERNA).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn andra_filer(lager: &Lager, gor: impl FnOnce(&mut Schemafiler)) -> Result<(), Text> {
    let mut filer = alla_filer(lager);
    gor(&mut filer);
    let text = serde_json::to_string(&filer).map_err(|e| Text::lika(&e.to_string()))?;
    lager.skriv_text(FILERNA, &text)
}

/// Filerna från schemats senaste körning.
pub fn filer(lager: &Lager, id: &str) -> Vec<Parfiler> {
    alla_filer(lager).remove(id).unwrap_or_default()
}

pub fn spara_filer(lager: &Lager, id: &str, par: Vec<Parfiler>) -> Result<(), Text> {
    andra_filer(lager, |filer| {
        filer.insert(id.to_owned(), par);
    })
}

/// Användaren har kopierat eller flyttat filerna själv, så de väntar inte längre
/// i de scheman som gäller samma mappar.
pub fn atgardade<'a>(
    lager: &Lager,
    mappar: &[String; 2],
    platser: impl IntoIterator<Item = &'a str>,
) -> Result<(), Text> {
    let platser: HashSet<_> = (platser.into_iter())
        .map(|plats| nyckel(Path::new(plats)))
        .collect();
    let mut alla = alla_filer(lager);
    let mut klara = Vec::new();
    for (id, par) in &mut alla {
        for par in par.iter_mut().filter(|par| par.mappar == *mappar) {
            for grupp in &mut par.grupper {
                let fore = grupp.filer.len();
                grupp.filer.retain(|fil| {
                    let plats = fil.kalla.as_ref().or(fil.mal.as_ref());
                    plats.is_none_or(|plats| !platser.contains(&nyckel(Path::new(plats))))
                });
                let antal = fore - grupp.filer.len();
                if antal > 0 {
                    grupp.antal -= antal;
                    klara.push((id.clone(), grupp.slag, antal));
                }
            }
            par.grupper.retain(|grupp| grupp.antal > 0);
        }
    }
    if klara.is_empty() {
        return Ok(());
    }
    andra_filer(lager, |filer| *filer = alla)?;
    for (id, slag, antal) in klara {
        andra(lager, &id, |lage| {
            let par = lage.korning.iter_mut().flat_map(|korning| &mut korning.par);
            for par in par.filter(|par| par.mappar == *mappar) {
                let kvar = match slag {
                    Slag::Ny => &mut par.okopierade,
                    Slag::Raderad => &mut par.raderade,
                    Slag::Skiljer => &mut par.vantar,
                };
                *kvar = kvar.saturating_sub(antal);
            }
        })?;
    }
    Ok(())
}

/// Tider som redan har varit ska inte köras.
fn fran_nu(lager: &Lager, id: &str) -> Result<(), Text> {
    andra(lager, id, |lage| {
        lage.till = minuter().unwrap_or(i64::MAX);
    })
}

/// Den senaste körningen, och om användaren redan har sett den.
pub fn senaste(lager: &Lager, id: &str) -> Option<(Korning, bool)> {
    let lage = las(lager).remove(id)?;
    Some((lage.korning?, lage.sedd))
}

pub fn sedd(lager: &Lager, id: &str) -> Result<(), Text> {
    andra(lager, id, |lage| lage.sedd = true)
}

/// Hur många filer målet hade senast det inte var tomt. 0 om det inte är känt.
pub fn i_malet(lager: &Lager, id: &str, mal: &str) -> usize {
    let lage = las(lager).remove(id).unwrap_or_default();
    lage.i_malet.get(mal).copied().unwrap_or(0)
}

pub fn minns_malet(lager: &Lager, id: &str, mal: &str, antal: usize) -> Result<(), Text> {
    if antal == 0 {
        return Ok(());
    }
    andra(lager, id, |lage| {
        lage.i_malet.insert(mal.to_owned(), antal);
    })
}

/// Om schemat redan har fört över filer åt båda håll mellan mapparna.
pub fn synkat(lager: &Lager, id: &str, par: &str) -> bool {
    las(lager)
        .get(id)
        .is_some_and(|lage| lage.synkade.contains(par))
}

pub fn minns_synkat(lager: &Lager, id: &str, par: &str, synkat: bool) -> Result<(), Text> {
    if self::synkat(lager, id, par) == synkat {
        return Ok(());
    }
    andra(lager, id, |lage| {
        if synkat {
            lage.synkade.insert(par.to_owned());
        } else {
            lage.synkade.remove(par);
        }
    })
}

/// Id för de scheman som ska köras nu, i tidsordning. Har flera tider missats
/// blir det en körning. Tider före `tidigast` räknas inte.
pub fn att_kora(lager: &Lager, aven_stangt: bool, tidigast: i64, nu: i64) -> Vec<String> {
    let lagen = las(lager);
    let mut okanda = Vec::new();
    let mut dags = Vec::new();
    let profiler = lager.profiler().unwrap_or_default();
    for schema in profiler.into_iter().flat_map(|p| p.scheman) {
        let Some(lage) = lagen.get(&schema.id) else {
            okanda.push(schema.id);
            continue;
        };
        // En pausad körning fortsätter bara när användaren säger till.
        let pausad = (lage.korning.as_ref()).is_some_and(|korning| korning.pausad.is_some());
        if !schema.pa || schema.aven_stangt != aven_stangt || pausad {
            continue;
        }
        if let Some(tid) = schema.senast(nu) {
            if tid > lage.till && tid >= tidigast {
                dags.push((tid, schema.id));
            }
        }
    }
    // Filen är skadad eller borttagen. Börja om härifrån.
    for id in okanda {
        let _ = andra(lager, &id, |lage| lage.till = nu);
    }
    dags.sort_by_key(|(tid, _)| *tid);
    dags.into_iter().map(|(_, id)| id).collect()
}

/// En körning som pågår. Bara en i taget, även om flera program är öppna.
pub struct Pagaende<'a> {
    lager: &'a Lager,
    id: String,
    /// Är körningen en fortsättning finns det som hände före pausen med.
    korning: Korning,
    _las: std::fs::File,
}

impl<'a> Pagaende<'a> {
    /// `None` om ett annat schema redan körs.
    pub fn borja(lager: &'a Lager, id: &str) -> Result<Option<Self>, Text> {
        // Fönstret håller i filen ett ögonblick när det frågar om något körs.
        let mut las = lager.las_ensam(LAS)?;
        for _ in 0..5 {
            if las.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(40));
                las = lager.las_ensam(LAS)?;
            }
        }
        let Some(las) = las else {
            return Ok(None);
        };
        lager.skriv_text(STOPP, "")?;
        let forlopp = Forlopp {
            id: id.to_owned(),
            ..Forlopp::default()
        };
        visa_forlopp(lager, &forlopp)?;
        let mut korning = Korning {
            id: nytt_id(),
            borjade: klockan(),
            ..Korning::default()
        };
        andra(lager, id, |lage| {
            lage.till = minuter().unwrap_or(i64::MAX);
            lage.sedd = false;
            if let Some(fore) = lage.korning.take().filter(|k| k.pausad.is_some()) {
                korning = fore;
            }
            let pausad = korning.pausad.take();
            lage.korning = Some(korning.clone());
            korning.pausad = pausad;
        })?;
        Ok(Some(Self {
            lager,
            id: id.to_owned(),
            korning,
            _las: las,
        }))
    }

    /// Svaret som gällde före pausen, om det här är en fortsättning.
    pub fn fortsatter(&self) -> Option<Anda> {
        self.korning.pausad.as_ref().map(|paus| paus.anda)
    }

    /// Om pausen kom när filer kopierades eller verifierades. Då läses
    /// kopiorna först när körningen fortsätter.
    pub fn har_kopior_att_verifiera(&self) -> bool {
        let steg = self.korning.pausad.as_ref().map(|paus| paus.steg);
        matches!(steg, Some(Steg::Kopierar | Steg::Verifierar))
    }

    pub fn klar(self, par: Vec<Parkorning>, pausad: Option<Paus>) -> Result<Korning, Text> {
        let mut fore = self.korning;
        let slog_ihop = |mut par: Parkorning| {
            let samma = fore.par.iter().position(|fore| fore.mappar == par.mappar);
            if let Some(nr) = samma {
                par.lagg_till(fore.par.swap_remove(nr));
            }
            par.jamford = false;
            par
        };
        let par = par.into_iter().map(slog_ihop).collect();
        let fortsatter = fore.pausad.is_some();
        let mut korning = Korning {
            id: fore.id,
            borjade: fore.borjade,
            klar: pausad.is_none().then(klockan),
            pausad,
            par,
        };
        // Utan något att visa blir det ingen rapport.
        if !fortsatter && !korning.nagot() {
            korning.id.clear();
        }
        andra(self.lager, &self.id, |lage| {
            lage.korning = Some(korning.clone());
        })?;
        Ok(korning)
    }
}

/// Avslutar en pausad körning. Det som är kopierat finns kvar.
pub fn avsluta_pausad(lager: &Lager, id: &str) -> Result<(), Text> {
    let mut slutade = None;
    andra(lager, id, |lage| {
        let Some(korning) = lage.korning.as_mut().filter(|k| k.pausad.is_some()) else {
            return;
        };
        korning.pausad = None;
        korning.klar = Some(klockan());
        for par in &mut korning.par {
            par.besked = Some(stoppad());
        }
        lage.sedd = true;
        lage.till = minuter().unwrap_or(i64::MAX);
        slutade = Some(korning.clone());
    })?;
    slutade.map_or(Ok(()), |korning| {
        korningar::avsluta(lager, &korning.id, &korning)
    })
}

pub fn stoppad() -> Text {
    Text::ny("Du stoppade körningen", "You stopped the run")
}

/// Unikt, eftersom körningar inte kan börja samma millisekund.
pub fn nytt_id() -> String {
    let klocka = SystemTime::now().duration_since(UNIX_EPOCH);
    klocka.map_or(0, |tid| tid.as_millis()).to_string()
}

pub fn klockan() -> String {
    minuter().map(som_text).unwrap_or_default()
}

/// Om ett schema körs just nu, i det här eller ett annat program.
pub fn kors(lager: &Lager) -> bool {
    matches!(lager.las_ensam(LAS), Ok(None))
}

/// Varför en körning ska sluta innan den är klar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopp {
    Stoppa,
    /// Användaren kan fortsätta senare.
    Pausa,
}

pub fn stoppa(lager: &Lager, stopp: Stopp) -> Result<(), Text> {
    let text = match stopp {
        Stopp::Stoppa => "stopp",
        Stopp::Pausa => "paus",
    };
    lager.skriv_text(STOPP, text)
}

pub fn ska_stoppa(lager: &Lager) -> Option<Stopp> {
    match lager.text(STOPP).ok()?.as_str() {
        "" => None,
        "paus" => Some(Stopp::Pausa),
        _ => Some(Stopp::Stoppa),
    }
}

/// Varför inget ska kopieras av sig självt. Något annat än vanliga ändringar
/// kan ha hänt med mapparna, och då ska användaren titta först.
///
/// Nya filer är aldrig ovanliga. Från Källa
/// till Mål stoppas bara en tom källa, och ett mål som var fyllt förut
/// (`i_malet` filer) men nu är tomt. Åt båda håll stoppas också om många kända
/// filer är `borta` från en sida, som när fel disk är ansluten.
pub fn ovanligt(
    s: &Sammanfattning,
    riktning: Riktning,
    i_malet: usize,
    borta: Borta,
) -> Option<Text> {
    if riktning == Riktning::TillMalet {
        if s.a.antal == 0 && s.b.antal.max(i_malet as u64) > 0 {
            return Some(Text::ny(
                "Källa är tom, så inget har kopierats. Kontrollera att rätt mapp är vald och att \
                 disken är ansluten",
                "Source is empty, so nothing was copied. Check that the right folder is \
                 selected and that the drive is connected",
            ));
        }
        return (s.b.antal == 0 && i_malet > 0).then(|| {
            Text::av(|sprak| {
                skriv!(
                    sprak,
                    "Mål är tomt, men hade {i_malet} filer förra gången. Inget har kopierats. \
                     Kontrollera att rätt disk är ansluten",
                    "Target is empty, but had {i_malet} files last time. Nothing was copied. \
                     Check that the right drive is connected"
                )
            })
        });
    }
    if s.a.antal.max(s.b.antal) == 0 {
        return None;
    }
    if s.a.antal.min(s.b.antal) == 0 {
        return Some(Text::ny(
            "Den ena mappen är tom, så inget har kopierats. Kontrollera att rätt disk är ansluten",
            "One of the folders is empty, so nothing was copied. Check that the right drive is \
             connected",
        ));
    }
    let (sida, antal) = borta.storst();
    (antal > FATAL && antal * ANDEL > borta.av).then(|| {
        Text::av(|sprak| {
            let sida = rubrik(sida, sprak);
            skriv!(
                sprak,
                "{antal} filer har försvunnit från {sida} sedan de fanns på båda sidor. Inget har \
                 kopierats. Kontrollera att rätt disk är ansluten, och titta på filerna",
                "{antal} files have disappeared from {sida} since they were on both sides. Nothing \
                 was copied. Check that the right drive is connected, and look at the files"
            )
        })
    })
}

/// Vad användaren svarade när körningen hade stoppats av något ovanligt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anda {
    /// En vanlig körning.
    #[default]
    Nej,
    /// Kopiera, också det som är raderat på den ena sidan.
    Kopiera,
    /// Lägg det som är raderat på den ena sidan i papperskorgen på den andra.
    Rensa,
}

/// Varför en fil väntar på användaren.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vantar {
    /// Om filen är raderad på den ena sidan.
    pub raderad: bool,
    pub text: Text,
}

/// Vad ett schema ska göra med två mappar. Filerna anges med sin rad.
#[derive(Debug, Default)]
pub struct Arbete {
    /// Nya filer och mappar, och ändrade filer som ersätter den andra sidans.
    pub kopiera: Vec<Val>,
    /// Filer som är raderade på den andra sidan. `till` är sidan de ligger på.
    pub rensa: Vec<Val>,
    /// Tomma mappar som är raderade på den andra sidan.
    pub tomma: Vec<Val>,
    pub vantar: HashMap<usize, Vantar>,
    /// Filer med samma innehåll, där bara tiden skiljer.
    pub lika: Vec<usize>,
    /// Så många väntar bara för att papperskorgen inte är tillåten.
    pub utan_korg: usize,
    pub borta: Borta,
}

/// Sidan som raden finns på, om det bara är en.
fn ensam(rad: &Rad) -> Option<Sida> {
    match rad.kategori {
        Kategori::BaraPaA => Some(Sida::A),
        Kategori::BaraPaB => Some(Sida::B),
        _ => None,
    }
}

/// Fyller på det som saknas i målet. Allt annat får vara.
pub fn fyll_pa(s: &Sammanfattning) -> Arbete {
    let ny = |(nr, rad): (usize, &Rad)| {
        let till = Till::Malet;
        (ensam(rad) == Some(Sida::A) && kan_kopieras(rad, till)).then_some(Val { rad: nr, till })
    };
    let lika = |(nr, rad)| samma_innehall(rad).then_some(nr);
    Arbete {
        kopiera: s.rader.iter().enumerate().filter_map(ny).collect(),
        lika: s.rader.iter().enumerate().filter_map(lika).collect(),
        ..Arbete::default()
    }
}

/// För över det som är nytt, ändrat eller raderat på den ena sidan. Minnet säger
/// hur filen såg ut när den var lika på båda. Är den ändrad på båda sidor, eller
/// raderad på den ena och ändrad på den andra, väntar den på användaren.
///
/// `korgen` säger om papperskorgen är tillåten. Annars ersätts och rensas inget.
pub fn synka(s: &Sammanfattning, kanda: &Kanda, korgen: bool, anda: Anda) -> Arbete {
    let mut ut = Arbete::default();
    ut.borta.av = kanda.antal();
    for (nr, rad) in s.rader.iter().enumerate() {
        match (ensam(rad), &rad.a, &rad.b) {
            (Some(sida), a, b) => {
                let Some(fil) = a.as_ref().or(b.as_ref()) else {
                    continue;
                };
                ut.ensam((nr, rad), sida, fil, kanda, korgen, anda);
            }
            (None, Some(a), Some(b)) if samma_innehall(rad) && !ena_sidan(rad, [a, b], kanda) => {
                ut.lika.push(nr);
            }
            (None, Some(a), Some(b)) => match andrad(rad, [a, b], kanda) {
                Ok(_) if !korgen => ut.vanta_pa_korgen(nr, false),
                Ok(till) if kan_kopieras(rad, till) => ut.kopiera.push(Val { rad: nr, till }),
                Ok(_) => {}
                Err(text) => ut.vanta(nr, false, text),
            },
            _ => {}
        }
    }
    ut
}

impl Arbete {
    fn vanta(&mut self, nr: usize, raderad: bool, text: Text) {
        self.vantar.insert(nr, Vantar { raderad, text });
    }

    fn vanta_pa_korgen(&mut self, nr: usize, raderad: bool) {
        self.utan_korg += 1;
        self.vanta(nr, raderad, korgen_saknas());
    }

    fn ensam(
        &mut self,
        (nr, rad): (usize, &Rad),
        sida: Sida,
        fil: &Version,
        kanda: &Kanda,
        korgen: bool,
        anda: Anda,
    ) {
        let (har, dit) = match sida {
            Sida::A => (Till::Kallan, Till::Malet),
            Sida::B => (Till::Malet, Till::Kallan),
        };
        let kopia = Val { rad: nr, till: dit };
        if rad.mapp {
            if anda != Anda::Kopiera && kanda.har_mapp(&fil.plats) {
                if korgen {
                    self.tomma.push(Val { rad: nr, till: har });
                } else {
                    self.vanta_pa_korgen(nr, true);
                }
            } else if kan_kopieras(rad, dit) {
                self.kopiera.push(kopia);
            }
            return;
        }
        if !kanda.har(&fil.plats) {
            if kan_kopieras(rad, dit) {
                self.kopiera.push(kopia);
            }
            return;
        }
        *match sida {
            Sida::A => &mut self.borta.i_malet,
            Sida::B => &mut self.borta.i_kallan,
        } += 1;
        if anda == Anda::Kopiera {
            if kan_kopieras(rad, dit) {
                self.kopiera.push(kopia);
                return;
            }
            return self.vanta(nr, true, inte_kand());
        }
        match kanda.tillstand(&fil.plats) {
            Some(da) if !da.orord(sida, fil) => {
                let andra = if sida == Sida::A { Sida::B } else { Sida::A };
                self.vanta(
                    nr,
                    true,
                    Text::av(|s| {
                        skriv!(
                            s,
                            "Raderad i {}, men ändrad i {}.",
                            "Deleted in {}, but changed in {}.",
                            rubrik(andra, s),
                            rubrik(sida, s)
                        )
                    }),
                );
            }
            Some(_) if !korgen => self.vanta_pa_korgen(nr, true),
            Some(_) if rad.nekas.is_none() => self.rensa.push(Val { rad: nr, till: har }),
            _ => self.vanta(nr, true, inte_kand()),
        }
    }
}

fn samma_innehall(rad: &Rad) -> bool {
    rad.kategori == Kategori::Datum && rad.nekas.is_none()
}

/// Om filens tid är ändrad på precis en sida, så att den kan följa med.
fn ena_sidan(rad: &Rad, [a, b]: [&Version; 2], kanda: &Kanda) -> bool {
    !rad.en_timme
        && (kanda.tillstand(&a.plats))
            .is_some_and(|da| da.orord(Sida::A, a) != da.orord(Sida::B, b))
}

fn korgen_saknas() -> Text {
    Text::ny(
        "Väntar tills du har kryssat i Tillåt papperskorgen för mapparna.",
        "Waits until you have ticked Allow the recycle bin for the folders.",
    )
}

fn inte_kand() -> Text {
    Text::ny(
        "Raderad på den ena sidan. Pixynk vet inte vad som är rätt, så du får välja.",
        "Deleted on one side. Pixynk does not know what is right, so you choose.",
    )
}

/// Vart en fil som finns på båda sidor ska kopieras, eller varför den väntar.
fn andrad(rad: &Rad, [a, b]: [&Version; 2], kanda: &Kanda) -> Result<Till, Text> {
    if let Some(nekas) = &rad.nekas {
        return Err(nekas.clone());
    }
    let Some(da) = kanda.tillstand(&a.plats) else {
        return Err(Text::ny(
            "Skilde redan när schemat började, eller har ångrats. Välj vilken som ska gälla.",
            "Already differed when the schedule began, or was undone. Choose which one to keep.",
        ));
    };
    let (sida, till) = match (da.orord(Sida::A, a), da.orord(Sida::B, b)) {
        (false, true) => (Sida::A, Till::Malet),
        (true, false) => (Sida::B, Till::Kallan),
        (false, false) => return Err(Text::ny("Ändrad på båda sidor.", "Changed on both sides.")),
        // Verifieringen varnade för filen.
        (true, true) => return Err(rad.vad.clone().unwrap_or_default()),
    };
    if rad.en_timme || rad.trasig.contains(&sida) {
        return Err(rad.vad.clone().unwrap_or_default());
    }
    // En äldre fil ersätter aldrig en nyare, till exempel ett original som har
    // lagts tillbaka. Användaren väljer.
    let (ny, andra) = match sida {
        Sida::A => (a, b),
        Sida::B => (b, a),
    };
    if let (Some(ny), Some(andra)) = (ny.tid, andra.tid) {
        if ny.0 + TOLERANS < andra.0 {
            return Err(match sida {
                Sida::A => Text::ny(
                    "Ändrad i Källa, men filen i Mål har ett nyare ändringsdatum. Välj vilken som ska gälla.",
                    "Changed in Source, but the file in Target has a newer modified date. Choose which one to keep.",
                ),
                Sida::B => Text::ny(
                    "Ändrad i Mål, men filen i Källa har ett nyare ändringsdatum. Välj vilken som ska gälla.",
                    "Changed in Target, but the file in Source has a newer modified date. Choose which one to keep.",
                ),
            });
        }
    }
    Ok(till)
}

/// Lika gamla inom två sekunder, som i jämförelsen.
const TOLERANS: u64 = 2 * Tid::SEKUND;

/// Filer på båda sidor som skiljer.
pub fn skiljer(s: &Sammanfattning) -> usize {
    s.rader.iter().filter(|rad| ensam(rad).is_none()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema(dagar: [bool; 7]) -> Schema {
        Schema {
            id: String::new(),
            namn: String::new(),
            pa: true,
            dagar,
            timme: 20,
            minut: 30,
            aven_stangt: true,
            kopiera: true,
            riktning: Riktning::BadaHall,
            notis: true,
        }
    }

    fn vid(ar: i64, manad: i64, dag: i64, timme: i64, minut: i64) -> i64 {
        dygn(ar, manad, dag) * DYGN + timme * 60 + minut
    }

    #[test]
    fn datumen_stammer() {
        assert_eq!(dygn(1970, 1, 1), 0);
        assert_eq!(dygn(2000, 3, 1), 11_017);
        for dag in [-1, 0, 11_016, 11_017, 20_815, 47_541] {
            let text = som_text(dag * DYGN + 61);
            let del = |fran, till| text[fran..till].parse::<i64>().unwrap();
            assert_eq!(dygn(del(0, 4), del(5, 7), del(8, 10)), dag, "{text}");
            assert!(text.ends_with(" 01:01"));
        }
        assert_eq!(som_text(vid(2028, 2, 29, 23, 59)), "2028-02-29 23:59");
    }

    #[test]
    fn tiden_raknas_for_valda_dagar() {
        // Den 28 december 2026 är en måndag.
        let alla = schema([true; 7]);
        let nu = vid(2026, 12, 28, 20, 30);
        assert_eq!(alla.senast(nu), Some(nu));
        assert_eq!(alla.nasta(nu), Some(nu + DYGN));
        assert_eq!(alla.senast(nu - 1), Some(nu - DYGN));
        let mut dagar = [false; 7];
        dagar[0] = true;
        let mandag = schema(dagar);
        assert_eq!(mandag.senast(nu + 10), Some(nu));
        assert_eq!(mandag.nasta(nu), Some(nu + 7 * DYGN));
        assert_eq!(mandag.senast(nu - 1), Some(nu - 7 * DYGN));
        assert!(schema([false; 7]).kontrollera().is_err());
        assert_eq!(schema([false; 7]).nasta(nu), None);
    }

    #[test]
    fn bara_manga_raderade_stoppar_at_bada_hall() {
        let ovanligt = |s: &Sammanfattning, i_kallan, i_malet, av| {
            let borta = Borta {
                i_kallan,
                i_malet,
                av,
            };
            ovanligt(s, Riktning::BadaHall, 0, borta)
        };
        let mut s = Sammanfattning::default();
        assert_eq!(ovanligt(&s, 0, 0, 0), None);
        (s.a.antal, s.bara_pa_a) = (3, 3);
        assert!(ovanligt(&s, 0, 0, 0).unwrap().sv.contains("tom"));
        // Nya filer stoppar aldrig, hur många de än är.
        (s.a.antal, s.b.antal, s.bara_pa_a) = (5000, 100, 4900);
        assert_eq!(ovanligt(&s, 0, 0, 100), None);
        assert_eq!(ovanligt(&s, 0, 200, 300), None);
        assert_eq!(ovanligt(&s, 0, 201, 1005), None);
        let text = ovanligt(&s, 7, 201, 1004).unwrap();
        assert!(text.sv.starts_with("201 filer har försvunnit från Mål"));
        let text = ovanligt(&s, 300, 0, 1000).unwrap();
        assert!(text.sv.starts_with("300 filer har försvunnit från Källa"));
    }

    #[test]
    fn nya_filer_stoppar_aldrig_fran_kalla_till_mal() {
        let ovanligt =
            |s: &Sammanfattning, forut| ovanligt(s, Riktning::TillMalet, forut, Borta::default());
        let mut s = Sammanfattning::default();
        assert_eq!(ovanligt(&s, 0), None);
        assert!(ovanligt(&s, 5).unwrap().sv.starts_with("Källa är tom"));
        (s.a.antal, s.bara_pa_a) = (1063, 1063);
        assert_eq!(ovanligt(&s, 0), None);
        let tomt = ovanligt(&s, 789).unwrap().sv;
        assert!(tomt.starts_with("Mål är tomt") && tomt.contains("789"));
        (s.b.antal, s.bara_pa_a) = (789, 298);
        assert_eq!(ovanligt(&s, 789), None);
        s.a.antal = 0;
        assert!(ovanligt(&s, 0).unwrap().sv.starts_with("Källa är tom"));
    }
}
