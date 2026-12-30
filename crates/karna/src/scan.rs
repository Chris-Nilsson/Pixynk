//! Första passet: läser namn, storlek och tid för alla filer på en sida.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::filter::Filter;
use crate::kalla::{namnnyckel, Kalla, Lasfel, Tid, Typ};
use crate::urval::Urval;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fil {
    pub sokvag: PathBuf,
    pub storlek: u64,
    pub andrad: Tid,
    pub bara_i_molnet: bool,
}

/// Något som inte lästes. Det kan finnas filer där som vi inte känner till.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Olast {
    pub sokvag: PathBuf,
    pub orsak: Orsak,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Orsak {
    Fel(Lasfel),
    /// En länk till en annan plats, som aldrig följs.
    Lank,
}

/// Så många dolda filer per mönster som visas med namn. Alla räknas.
pub const MAX_NAMN: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dolda {
    pub filer: u64,
    /// Mappar som mönstret döljer. Mapparna inuti dem räknas inte.
    pub mappar: u64,
    /// De första dolda filerna, högst `MAX_NAMN`, så att användaren ser vad som döljs.
    pub namn: Vec<PathBuf>,
    /// En dold mapp gick inte att räkna färdigt.
    pub ofullstandigt: bool,
}

/// Nyckeln är sökvägen i NFC och gemener, med `\` mellan delarna.
pub type Nyckel = String;

#[derive(Debug, Default)]
pub struct Inlasning {
    /// Flera filer kan ha samma nyckel om namnen bara skiljer i skiftläge.
    pub filer: BTreeMap<Nyckel, Vec<Fil>>,
    pub mappar: BTreeMap<Nyckel, PathBuf>,
    pub olasta: BTreeMap<Nyckel, Olast>,
    /// Antal dolda filer per mönster.
    pub dolda: BTreeMap<String, Dolda>,
    /// Mappar som har kryssats ur, utan att räkna deras undermappar.
    pub bortvalda: u64,
    pub antal: u64,
    pub storlek: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Skanningsfel {
    Avbruten,
    /// Hela sidan gick inte att läsa.
    Borta(Lasfel),
}

struct Mapp {
    sokvag: PathBuf,
    nyckel: Nyckel,
    /// Mönstret som döljer mappen, om den är dold.
    dold_av: Option<String>,
    /// Om filerna direkt i mappen ska läsas.
    vald: bool,
}

/// `fortsatt` får antalet hittills lästa filer och svarar nej för att avbryta.
pub fn las_in(
    kalla: &dyn Kalla,
    filter: &Filter,
    urval: &Urval,
    fortsatt: &dyn Fn(u64) -> bool,
) -> Result<Inlasning, Skanningsfel> {
    let mut resultat = Inlasning::default();
    let mut kvar = vec![Mapp {
        sokvag: PathBuf::new(),
        nyckel: String::new(),
        dold_av: None,
        vald: urval.vald(""),
    }];
    while let Some(mapp) = kvar.pop() {
        if !fortsatt(resultat.antal) {
            return Err(Skanningsfel::Avbruten);
        }
        let poster = match kalla.lista(&mapp.sokvag) {
            Ok(poster) => poster,
            Err(fel) => {
                kalla.kontrollera_rot().map_err(Skanningsfel::Borta)?;
                if mapp.nyckel.is_empty() {
                    return Err(Skanningsfel::Borta(fel));
                }
                if let Some(monster) = mapp.dold_av {
                    resultat.dolda.entry(monster).or_default().ofullstandigt = true;
                } else {
                    resultat.olasta.insert(
                        mapp.nyckel,
                        Olast {
                            sokvag: mapp.sokvag,
                            orsak: Orsak::Fel(fel),
                        },
                    );
                }
                continue;
            }
        };
        for post in poster {
            if !mapp.vald && post.typ != Typ::Mapp {
                continue;
            }
            let namn = namnnyckel(&post.namn);
            let dold_av = mapp
                .dold_av
                .clone()
                .or_else(|| filter.doljer(&namn).map(str::to_owned));
            let sokvag = mapp.sokvag.join(&post.namn);
            let nyckel = under(&mapp.nyckel, &namn);
            match (post.typ, dold_av) {
                (Typ::Mapp, dold_av) => {
                    let mut vald = mapp.vald;
                    if let Some(monster) = &dold_av {
                        if !vald {
                            continue;
                        }
                        let dolda = resultat.dolda.entry(monster.clone()).or_default();
                        dolda.mappar += u64::from(mapp.dold_av.is_none());
                    } else {
                        resultat.mappar.insert(nyckel.clone(), sokvag.clone());
                        vald = urval.vald(&nyckel);
                        if mapp.vald && !vald {
                            resultat.bortvalda += 1;
                        }
                        if !vald && !urval.vald_inuti(&nyckel) {
                            continue;
                        }
                    }
                    kvar.push(Mapp {
                        sokvag,
                        nyckel,
                        dold_av,
                        vald,
                    });
                }
                (_, Some(monster)) => {
                    let dolda = resultat.dolda.entry(monster).or_default();
                    dolda.filer += 1;
                    if dolda.namn.len() < MAX_NAMN {
                        dolda.namn.push(sokvag);
                    }
                }
                (Typ::Lank, None) => {
                    let orsak = Orsak::Lank;
                    resultat.olasta.insert(nyckel, Olast { sokvag, orsak });
                }
                (
                    Typ::Fil {
                        storlek,
                        andrad,
                        bara_i_molnet,
                    },
                    None,
                ) => {
                    resultat.antal += 1;
                    resultat.storlek += storlek;
                    resultat.filer.entry(nyckel).or_default().push(Fil {
                        sokvag,
                        storlek,
                        andrad,
                        bara_i_molnet,
                    });
                }
            }
        }
    }
    Ok(resultat)
}

fn under(mapp: &str, namn: &str) -> Nyckel {
    if mapp.is_empty() {
        namn.to_owned()
    } else {
        format!("{mapp}\\{namn}")
    }
}

/// Mappen som nyckeln ligger i. Roten har den tomma nyckeln.
pub fn mapp_av(nyckel: &str) -> &str {
    nyckel.rsplit_once('\\').map_or("", |(mapp, _)| mapp)
}

impl Inlasning {
    /// Den olästa plats som nyckeln ligger på eller under, om någon.
    pub fn olast_vid(&self, nyckel: &str) -> Option<&Olast> {
        let mut del = nyckel;
        loop {
            if let Some(olast) = self.olasta.get(del) {
                return Some(olast);
            }
            if del.is_empty() {
                return None;
            }
            del = mapp_av(del);
        }
    }

    pub fn mapp_finns(&self, nyckel: &str) -> bool {
        nyckel.is_empty() || self.mappar.contains_key(nyckel)
    }

    pub fn mappens_sokvag(&self, nyckel: &str) -> &Path {
        self.mappar.get(nyckel).map_or(Path::new(""), |p| p)
    }
}
