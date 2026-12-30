//! En profil: vilka mappar som jämförs, och hur.

use std::collections::BTreeMap;

use karna::filter::{Filter, STANDARD};
use karna::urval::Urval;
use serde::{Deserialize, Serialize};

use crate::schema::Schema;

/// Äldre versioner sparade också egna namn på sidorna. De läses inte längre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profil {
    pub namn: String,
    pub par: Vec<Mappar>,
    pub filter: Vec<String>,
    /// När profilen körs av sig själv. Ändras bara genom `schema`.
    #[serde(default)]
    pub scheman: Vec<Schema>,
}

/// Två mappar som jämförs med varandra: källan och målet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mappar {
    pub a: Mapp,
    pub b: Mapp,
    /// Undermappar som har kryssats i eller ur, se `karna::urval`.
    pub urval: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mapp {
    pub sokvag: String,
    /// Diskens serienummer, för diskar som sitter i eller ansluts till datorn.
    pub volym: Option<u32>,
}

impl Profil {
    /// En tom profil med standardfiltret.
    pub fn ny() -> Self {
        Self {
            namn: String::new(),
            par: Vec::new(),
            filter: STANDARD.iter().map(|&m| m.to_owned()).collect(),
            scheman: Vec::new(),
        }
    }

    pub fn filter(&self) -> Filter {
        filter(&self.filter)
    }
}

/// Tomma rader är inga mönster.
pub fn filter(monster: &[String]) -> Filter {
    Filter::ny(monster.iter().map(|m| m.trim()).filter(|m| !m.is_empty()))
}

impl Mappar {
    pub fn urval(&self) -> Urval {
        Urval::ny(self.urval.clone())
    }
}
