//! Rapporten över en kopiering, eller något som gjordes med papperskorgen: en
//! rad i taget på disken, och en vy av dem i fönstret. En rapport utan sista rad blev avbruten av ett strömavbrott eller
//! liknande, och det syns i vyn.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use karna::kalla::{Diskkalla, Kalla, Typ};
use karna::plan::Till;
use karna::text::Text;
use serde::{Deserialize, Serialize};

use crate::disk::pa_natverket;

/// Format 1 saknar kontrollsummor, så de kopieringarna går inte att ångra.
pub(crate) const FORMAT: u32 = 2;
const BORJAN: &str = "Rapport ";
const SLUTET: &str = ".jsonl";
/// Räcker till ungefär en miljon filer.
const MAX_STORLEK: u64 = 600 << 20;

/// Vad rapporten handlar om.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slag {
    #[default]
    Kopiering,
    /// Filer som användaren flyttade till papperskorgen.
    Papperskorg,
    /// En kopiering som ångrades.
    Angring,
    Aterstallning,
    /// Filer som raderades för gott ur papperskorgen.
    Radering,
    /// Filer som bytte plats. Bara i rapporter från 0.12.0 till 0.12.2.
    Omflytt,
}

impl Slag {
    pub(crate) fn kan_angras(self) -> bool {
        self == Self::Kopiering
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum Rad {
    Start {
        format: u32,
        tid: String,
        kalla: String,
        mal: String,
        /// Om användaren hade tillåtit kopiering med en nätverksmapp.
        #[serde(default)]
        natverk: bool,
        #[serde(default)]
        slag: Slag,
        /// Kopieringen som ångras.
        #[serde(default)]
        av: Option<String>,
        /// Mapparna som användaren valde dem, och diskarnas serienummer.
        #[serde(default)]
        valda: [String; 2],
        #[serde(default)]
        volymer: [u32; 2],
    },
    /// En fil i planen, och sidan som den hamnar på eller tas ifrån. Den
    /// första har nummer 0.
    Fil {
        sokvag: String,
        till: Till,
        storlek: u64,
        ersatter: bool,
        /// Platsen som filen hade förut. Bara i rapporter från 0.12.0 till
        /// 0.12.2, som kunde flytta filer inom en sida.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fran: Option<String>,
        /// Om det är en mapp utan filer.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mapp: bool,
    },
    /// En mapp som saknades före kopieringen. När den ångras tas mappen bort
    /// igen, om den är tom.
    NyMapp {
        sokvag: String,
        till: Till,
    },
    Utfall {
        nr: usize,
        #[serde(flatten)]
        utfall: Utfall,
    },
    Meddelande {
        text: Text,
    },
    Slut {
        avbruten: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Utfall {
    /// Saknas när allt gick bra. En kopia är då läst och har samma innehåll
    /// som originalet.
    pub fel: Option<Text>,
    /// Var i papperskorgen den ersatta eller flyttade filen ligger.
    pub undanlagd: Option<String>,
    /// Kopians kontrollsumma, som behövs för att ångra.
    #[serde(default)]
    pub summa: Option<String>,
    /// Kopierad, men användaren avbröt innan kopian var läst. `fel` säger det
    /// också i ord.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub overifierad: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lage {
    Klar,
    Avbruten,
    /// Programmet hann inte skriva klart rapporten.
    Ofullstandig,
}

/// Det som fönstret visar.
#[derive(Debug, Serialize)]
pub struct Rapport {
    /// Pekar ut rapporten när fönstret vill visa en av filerna.
    pub tid: String,
    pub kalla: String,
    pub mal: String,
    pub lage: Lage,
    pub slag: Slag,
    /// Tiden för kopieringen som ångras.
    pub av: Option<String>,
    pub filer: Vec<Fil>,
    pub meddelanden: Vec<Text>,
    /// Numren på filerna som är ångrade efteråt.
    pub angrade: BTreeSet<usize>,
    #[serde(skip)]
    pub(crate) nya_mappar: Vec<(Till, String)>,
    #[serde(skip)]
    natverk: bool,
    /// Mapparna som användaren valde dem. Tomma i äldre rapporter.
    #[serde(skip)]
    pub valda: [String; 2],
    #[serde(skip)]
    pub(crate) volymer: [u32; 2],
}

#[derive(Debug, Serialize)]
pub struct Fil {
    pub sokvag: String,
    pub till: Till,
    pub storlek: u64,
    pub ersatter: bool,
    /// Platsen som filen hade förut, i äldre rapporter.
    pub fran: Option<String>,
    pub mapp: bool,
    /// Saknas om kopieringen avbröts innan det blev filens tur, eller om
    /// programmet inte hann kontrollera den.
    pub utfall: Option<Utfall>,
}

impl Fil {
    pub fn klar(&self) -> bool {
        self.utfall.as_ref().is_some_and(|u| u.fel.is_none())
    }

    pub fn overifierad(&self) -> bool {
        self.utfall.as_ref().is_some_and(|u| u.overifierad)
    }
}

impl Rapport {
    /// Ger `None` om raderna inte är en rapport.
    pub fn ny(rader: impl IntoIterator<Item = Rad>) -> Option<Self> {
        let mut rader = rader.into_iter();
        let Rad::Start {
            format: 1 | FORMAT,
            tid,
            kalla,
            mal,
            natverk,
            slag,
            av,
            valda,
            volymer,
        } = rader.next()?
        else {
            return None;
        };
        let mut rapport = Self {
            tid,
            kalla,
            mal,
            lage: Lage::Ofullstandig,
            slag,
            av,
            filer: Vec::new(),
            meddelanden: Vec::new(),
            angrade: BTreeSet::new(),
            nya_mappar: Vec::new(),
            natverk,
            valda,
            volymer,
        };
        for rad in rader {
            match rad {
                Rad::Start { .. } => return None,
                Rad::Fil {
                    sokvag,
                    till,
                    storlek,
                    ersatter,
                    fran,
                    mapp,
                } => rapport.filer.push(Fil {
                    sokvag,
                    till,
                    storlek,
                    ersatter,
                    fran,
                    mapp,
                    utfall: None,
                }),
                Rad::NyMapp { sokvag, till } => rapport.nya_mappar.push((till, sokvag)),
                Rad::Utfall { nr, utfall } => rapport.filer.get_mut(nr)?.utfall = Some(utfall),
                Rad::Meddelande { text } => rapport.meddelanden.push(text),
                Rad::Slut { avbruten: true } => rapport.lage = Lage::Avbruten,
                Rad::Slut { avbruten: false } => rapport.lage = Lage::Klar,
            }
        }
        Some(rapport)
    }

    /// Filen på sin plats, eller den ersatta eller flyttade filen i
    /// papperskorgen.
    pub fn plats(&self, nr: usize, undanlagd: bool) -> Option<PathBuf> {
        let fil = self.filer.get(nr)?;
        if undanlagd {
            return Some(fil.utfall.as_ref()?.undanlagd.as_ref()?.into());
        }
        let rot = match fil.till {
            Till::Malet => &self.mal,
            Till::Kallan => &self.kalla,
        };
        Some(Path::new(rot).join(&fil.sokvag))
    }

    fn tillaten_plats(&self, nr: usize, undanlagd: bool) -> Result<PathBuf, Text> {
        let plats = self.plats(nr, undanlagd).ok_or_else(ingen_rapport)?;
        if pa_natverket(&plats)? && !self.natverk {
            return Err(Text::ny(
                "Mappen ligger på nätverket, som inte var tillåtet för kopieringen",
                "The folder is on the network, which was not allowed for the copying",
            ));
        }
        Ok(plats)
    }

    /// Den gamla filen i papperskorgen och den som ersatte den.
    pub fn versioner(&self, nr: usize) -> Result<[PathBuf; 2], Text> {
        Ok([
            self.tillaten_plats(nr, true)?,
            self.tillaten_plats(nr, false)?,
        ])
    }

    /// Öppnar Utforskaren med filen markerad. På en annan dator bara om
    /// användaren hade tillåtit nätverket för just den kopieringen.
    pub fn visa_i_utforskaren(&self, nr: usize, undanlagd: bool) -> Result<(), Text> {
        let plats = self.tillaten_plats(nr, undanlagd)?;
        karna::visa_i_utforskaren(&plats).map_err(|_| {
            Text::ny(
                "Filen kunde inte visas. Den kan ha flyttats eller raderats",
                "The file could not be shown. It may have been moved or deleted",
            )
        })
    }
}

pub(crate) fn filnamn(tid: &str) -> String {
    format!("{BORJAN}{tid}{SLUTET}")
}

/// Tiderna för alla sparade rapporter, den nyaste först.
pub fn sparade(mapp: &Path) -> Result<Vec<String>, Text> {
    if !mapp.is_dir() {
        return Ok(Vec::new());
    }
    let poster = Diskkalla::ny(mapp)
        .and_then(|kalla| kalla.lista(Path::new("")))
        .map_err(|fel| fel.0)?;
    let mut tider: Vec<_> = poster
        .into_iter()
        .filter(|post| matches!(post.typ, Typ::Fil { .. }))
        .filter_map(|post| {
            let namn = post.namn.into_string().ok()?;
            let tid = namn.strip_prefix(BORJAN)?.strip_suffix(SLUTET)?;
            Some(tid.to_owned())
        })
        .collect();
    tider.sort_by(|a, b| b.cmp(a));
    Ok(tider)
}

/// De sparade rapporterna och vad de handlar om, den nyaste först.
pub fn lista(mapp: &Path) -> Result<Vec<(String, Slag)>, Text> {
    Ok(sparade(mapp)?
        .into_iter()
        .map(|tid| {
            let slag = forsta_raden(mapp, &tid).map_or(Slag::default(), |(slag, _)| slag);
            (tid, slag)
        })
        .collect())
}

/// Vad rapporten handlar om, och vilken kopiering den ångrar.
fn forsta_raden(mapp: &Path, tid: &str) -> Option<(Slag, Option<String>)> {
    let kalla = Diskkalla::ny(mapp).ok()?;
    let mut rad = Vec::new();
    BufReader::new(kalla.oppna(Path::new(&filnamn(tid))).ok()?)
        .take(1 << 20)
        .read_until(b'\n', &mut rad)
        .ok()?;
    match serde_json::from_slice(&rad).ok()? {
        Rad::Start { slag, av, .. } => Some((slag, av)),
        _ => None,
    }
}

/// Läser en rapport som `sparade` har gett tiden för. En kopiering visar
/// också vilka filer som är ångrade sedan dess.
pub fn las(mapp: &Path, tid: &str) -> Result<Rapport, Text> {
    let mut rapport = las_utan_angrade(mapp, tid)?;
    if rapport.slag.kan_angras() && !rapport.valda[0].is_empty() {
        let senare = sparade(mapp)?;
        for senare in senare.iter().take_while(|senare| *senare != tid) {
            if forsta_raden(mapp, senare).and_then(|(_, av)| av).as_deref() != Some(tid) {
                continue;
            }
            let angring = las_utan_angrade(mapp, senare)?;
            let klara: BTreeSet<_> = (angring.filer.iter())
                .filter(|fil| fil.klar())
                .map(|fil| (fil.till, fil.sokvag.as_str()))
                .collect();
            let nummer = (rapport.filer.iter().enumerate())
                .filter(|(_, fil)| klara.contains(&(fil.till, fil.sokvag.as_str())))
                .map(|(nr, _)| nr);
            rapport.angrade.extend(nummer.collect::<Vec<_>>());
        }
    }
    Ok(rapport)
}

pub(crate) fn las_utan_angrade(mapp: &Path, tid: &str) -> Result<Rapport, Text> {
    if !sparade(mapp)?.iter().any(|sparad| sparad == tid) {
        return Err(ingen_rapport());
    }
    let mut text = Vec::new();
    Diskkalla::ny(mapp)
        .and_then(|kalla| {
            kalla
                .oppna(Path::new(&filnamn(tid)))?
                .take(MAX_STORLEK)
                .read_to_end(&mut text)?;
            Ok(())
        })
        .map_err(|fel| fel.0)?;
    // Den sista raden kan vara halv om strömmen gick.
    let rader = text
        .split(|&byte| byte == b'\n')
        .map_while(|rad| serde_json::from_slice(rad).ok());
    Rapport::ny(rader)
        .filter(|rapport| rapport.tid == tid)
        .ok_or_else(ingen_rapport)
}

fn ingen_rapport() -> Text {
    Text::ny(
        "Rapporten finns inte eller går inte att läsa",
        "The report does not exist or cannot be read",
    )
}
