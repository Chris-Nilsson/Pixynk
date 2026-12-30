//! Vanliga jämförelser och kopieringar som användaren har pausat. De ligger kvar
//! även om datorn startas om, och fortsätter aldrig av sig själva.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use karna::plan::Planpost;
use karna::text::Text;
use serde::{Deserialize, Serialize};

use crate::korning::{Svar, Utfall};
use crate::lager::Lager;
use crate::minne::nyckel;
use crate::planering::{ar_kvar, Val};
use crate::profil::Profil;
use crate::schema::{klockan, nytt_id, Parkorning};

const FILEN: &str = "pausade.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pausad {
    pub id: String,
    /// Mapparna som de var. En kopiering har bara ett par.
    pub profil: Profil,
    pub nar: String,
    /// Saknas om det var jämförelsen som pausades.
    pub kopiering: Option<Pauskopiering>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pauskopiering {
    pub borjade: String,
    /// Filerna som inte är kopierade, eller inte verifierade.
    pub poster: Vec<Planpost>,
    /// Det som är kvar att kopiera.
    pub filer: usize,
    pub byte: u64,
    /// Kopiorna som inte är verifierade än. De verifieras först när
    /// kopieringen fortsätter.
    #[serde(default)]
    pub overifierade: Vec<String>,
    #[serde(default)]
    pub verifiera_byte: u64,
    /// Det som hände före pausen.
    pub gjort: Parkorning,
}

pub fn lista(lager: &Lager) -> Result<Vec<Pausad>, Text> {
    let text = lager.text(FILEN)?;
    if text.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&text).map_err(|e| Text::lika(&e.to_string()))
}

fn skriv(lager: &Lager, alla: &[Pausad]) -> Result<(), Text> {
    let text = serde_json::to_string(alla).map_err(|e| Text::lika(&e.to_string()))?;
    lager.skriv_text(FILEN, &text)
}

pub fn las(lager: &Lager, id: &str) -> Result<Pausad, Text> {
    let hittad = lista(lager)?.into_iter().find(|pausad| pausad.id == id);
    hittad.ok_or_else(|| Text::ny("Det är inte pausat längre", "It is no longer paused"))
}

/// Sparar en paus, i stället för en äldre med samma id.
pub fn spara(lager: &Lager, pausad: Pausad) -> Result<(), Text> {
    // En skadad fil får inte hindra en ny paus.
    let mut alla = lista(lager).unwrap_or_default();
    alla.retain(|annan| annan.id != pausad.id);
    alla.insert(0, pausad);
    skriv(lager, &alla)
}

/// En ny jämförelse av profilen ersätter en som var pausad. `paus` är om den
/// själv pausades.
pub fn jamforelse(lager: &Lager, profil: &Profil, paus: bool) -> Result<(), Text> {
    let alla = lista(lager).unwrap_or_default();
    let mut kvar = alla.clone();
    kvar.retain(|pausad| {
        pausad.kopiering.is_some()
            || (&pausad.profil.namn, &pausad.profil.par) != (&profil.namn, &profil.par)
    });
    if paus {
        let pausad = Pausad {
            id: nytt_id(),
            profil: profil.clone(),
            nar: klockan(),
            kopiering: None,
        };
        kvar.insert(0, pausad);
    }
    if kvar == alla {
        return Ok(());
    }
    skriv(lager, &kvar)
}

pub fn ta_bort(lager: &Lager, id: &str) -> Result<(), Text> {
    let mut alla = lista(lager)?;
    alla.retain(|pausad| pausad.id != id);
    skriv(lager, &alla)
}

/// Vad som är kvar av en pausad kopiering, när mapparna är jämförda igen.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Kvar {
    /// Ska fortfarande kopieras.
    pub val: Vec<Val>,
    /// Är lika nu. De som inte var verifierade är lästa.
    pub lika: Vec<Planpost>,
    /// Ser inte ut som vid pausen, så de kopieras inte.
    pub andrade: Vec<String>,
}

pub fn kvar(svar: &Svar, poster: &[Planpost]) -> Result<Kvar, Text> {
    let s = match svar.par.first().map(|par| &par.utfall) {
        Some(Utfall::Klar(s)) => s,
        Some(Utfall::GickInte(fel)) => return Err(fel.clone()),
        Some(Utfall::Avbruten) | None => {
            return Err(Text::ny(
                "Jämförelsen avbröts",
                "The comparison was interrupted",
            ))
        }
    };
    let rader: HashMap<_, _> = (s.rader.iter().enumerate())
        .filter_map(|(nr, rad)| {
            let fil = rad.a.as_ref().or(rad.b.as_ref())?;
            Some((nyckel(&fil.plats), (nr, rad)))
        })
        .collect();
    let lika: HashSet<_> = s.lika.iter().map(|par| nyckel(&par.a.sokvag)).collect();
    let mut ut = Kvar::default();
    for post in poster {
        let plats = nyckel(Path::new(&post.sokvag));
        match rader.get(&plats) {
            Some((nr, rad)) if ar_kvar(rad, post) => ut.val.push(Val {
                rad: *nr,
                till: post.till,
            }),
            // En tom mapp som finns på båda sidor har ingen rad.
            None if post.mapp || lika.contains(&plats) => ut.lika.push(post.clone()),
            _ => ut.andrade.push(post.sokvag.clone()),
        }
    }
    Ok(ut)
}
