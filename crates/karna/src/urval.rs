//! Vilka undermappar som ska jämföras.

use std::collections::BTreeMap;

use crate::scan::{mapp_av, Nyckel};

/// Mappar som har kryssats i eller ur. En mapp utan egen regel följer mappen
/// den ligger i, så nya mappar kommer med om mappen ovanför är vald.
#[derive(Clone, Debug, Default)]
pub struct Urval {
    regler: BTreeMap<Nyckel, bool>,
}

impl Urval {
    pub fn ny(regler: BTreeMap<Nyckel, bool>) -> Self {
        Self { regler }
    }

    pub fn vald(&self, nyckel: &str) -> bool {
        let mut del = nyckel;
        loop {
            if let Some(vald) = self.regler.get(del) {
                return *vald;
            }
            if del.is_empty() {
                return true;
            }
            del = mapp_av(del);
        }
    }

    /// Om någon mapp inuti är ikryssad, även när mappen själv inte är det.
    pub fn vald_inuti(&self, nyckel: &str) -> bool {
        let borjan = if nyckel.is_empty() {
            String::new()
        } else {
            format!("{nyckel}\\")
        };
        self.regler
            .range(borjan.clone()..)
            .take_while(|(regel, _)| regel.starts_with(&borjan))
            .any(|(regel, vald)| *vald && regel != nyckel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urval(regler: &[(&str, bool)]) -> Urval {
        Urval::ny(regler.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect())
    }

    #[test]
    fn allt_ar_valt_fran_borjan() {
        assert!(Urval::default().vald("2010\\fest"));
    }

    #[test]
    fn narmaste_mapp_avgor() {
        let u = urval(&[("2010", false), ("2010\\fest", true)]);
        assert!(!u.vald("2010") && !u.vald("2010\\annat"));
        assert!(u.vald("2010\\fest\\kväll") && u.vald("20101"));
        assert!(u.vald_inuti("2010") && !u.vald_inuti("2010\\fest"));
    }

    #[test]
    fn bara_en_mapp_vald() {
        let u = urval(&[("", false), ("2010", true)]);
        assert!(!u.vald("2011") && u.vald("2010\\fest"));
        assert!(u.vald_inuti("") && !u.vald_inuti("2011"));
    }
}
