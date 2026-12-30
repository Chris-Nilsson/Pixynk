//! Följer en körning av schemat, och skriver hur långt den har kommit till en
//! fil i appens egen mapp. Fönstret kan vara ett annat program än det som kör.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use karna::plan::Planpost;
use tjanst::korning::Styrning;
use tjanst::lager::Lager;
use tjanst::schema::{self, Aktuell, Forlopp, Steg};

/// Tiden som hastigheten räknas på.
const HASTIGHET: Duration = Duration::from_secs(5);
/// Tiden som återstående tid räknas på. Längre, så att den hoppar mindre.
const KVAR: Duration = Duration::from_secs(60);

/// Byte per sekund, räknat på den senaste tiden.
#[derive(Default)]
struct Takt(VecDeque<(Instant, u64)>);

impl Takt {
    fn mat(&mut self, nu: Instant, byte: u64) {
        self.0.push_back((nu, byte));
        while self.0.get(1).is_some_and(|(tid, _)| nu - *tid >= KVAR) {
            self.0.pop_front();
        }
    }

    /// `None` tills det finns nog att räkna på.
    fn under(&self, langd: Duration) -> Option<u64> {
        let (nu, byte) = *self.0.back()?;
        let langt_nog = |(tid, _): &&(Instant, u64)| nu - *tid >= langd;
        let (da, fore) = *(self.0.iter().rev().find(langt_nog)).or_else(|| self.0.front())?;
        let tid = (nu - da).as_secs_f64();
        (tid >= 1.0).then(|| (byte.saturating_sub(fore) as f64 / tid) as u64)
    }
}

#[derive(Default)]
struct Lage {
    forlopp: Forlopp,
    /// Filerna i planen, i samma ordning.
    plan: Vec<Aktuell>,
    takt: Takt,
    skrivet: Forlopp,
}

pub struct Foljare(Mutex<Lage>);

impl Foljare {
    pub fn ny(id: &str) -> Self {
        Self(Mutex::new(Lage {
            forlopp: Forlopp {
                id: id.to_owned(),
                ..Forlopp::default()
            },
            ..Lage::default()
        }))
    }

    fn lage(&self) -> MutexGuard<'_, Lage> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn byt(&self, steg: Steg, plan: Option<Vec<Aktuell>>) {
        let mut lage = self.lage();
        if let Some(plan) = plan {
            lage.forlopp.alla_filer = plan.len();
            lage.forlopp.alla_byte = plan.iter().map(|fil| fil.storlek).sum();
            lage.plan = plan;
        }
        let forlopp = &mut lage.forlopp;
        forlopp.steg = steg;
        (forlopp.filer, forlopp.byte, forlopp.fil) = (0, 0, None);
        lage.takt = Takt::default();
    }

    /// Ett par, räknat från 1, ska kopieras.
    pub fn forbered(&self, par: usize) {
        self.byt(Steg::Forbereder, Some(Vec::new()));
        self.lage().forlopp.par = par;
    }

    /// `mappar` är hur många av raderna som är tomma mappar. De räknas inte.
    pub fn kopierar(&self, plan: Vec<Aktuell>, mappar: usize) {
        self.byt(Steg::Kopierar, Some(plan));
        self.lage().forlopp.alla_filer -= mappar;
    }

    /// Filerna läggs i papperskorgen. De läses inte, så bara antalet räknas.
    pub fn rensar(&self, plan: Vec<Aktuell>) {
        self.byt(Steg::Rensar, Some(plan));
        self.lage().forlopp.alla_byte = 0;
    }

    /// En fil är kopierad, verifierad eller lagd i papperskorgen.
    pub fn fil_klar(&self) {
        self.lage().forlopp.filer += 1;
    }

    /// Så många byte är klara i steget, och i filen med numret i planen.
    pub fn klart(&self, steg: Steg, byte: u64, fil: Option<(usize, u64)>) {
        if self.lage().forlopp.steg != steg {
            self.byt(steg, None);
        }
        let mut lage = self.lage();
        let fil = fil.and_then(|(nr, byte)| {
            let fil = lage.plan.get(nr)?.clone();
            Some(Aktuell { byte, ..fil })
        });
        lage.forlopp.byte = byte;
        lage.forlopp.fil = fil;
    }

    pub fn nu(&self) -> Forlopp {
        self.lage().forlopp.clone()
    }

    /// Sparar läget om det har ändrats. Anropas ungefär en gång i sekunden.
    pub fn skriv(&self, lager: &Lager, styrning: &Styrning) {
        let mut lage = self.lage();
        let Lage {
            forlopp,
            takt,
            skrivet,
            ..
        } = &mut *lage;
        if forlopp.steg == Steg::Jamfor {
            let jamfor = styrning.lage();
            (forlopp.par, forlopp.antal_par) = (jamfor.par, jamfor.antal_par);
            (forlopp.text, forlopp.andel) = (jamfor.text, jamfor.andel);
        } else {
            takt.mat(Instant::now(), forlopp.byte);
            forlopp.hastighet = takt.under(HASTIGHET);
            let kvar = forlopp.alla_byte.saturating_sub(forlopp.byte);
            let fart = takt.under(KVAR).filter(|fart| *fart > 0);
            forlopp.kvar = fart.map(|fart| kvar / fart);
        }
        if forlopp == skrivet {
            return;
        }
        *skrivet = forlopp.clone();
        let forlopp = forlopp.clone();
        drop(lage);
        // Går det inte att spara fortsätter körningen ändå.
        let _ = schema::visa_forlopp(lager, &forlopp);
    }
}

/// Filerna i en plan, till förloppet.
pub fn filer(poster: &[Planpost]) -> Vec<Aktuell> {
    let fil = |post: &Planpost| Aktuell {
        sokvag: post.sokvag.clone(),
        till: post.till,
        byte: 0,
        storlek: post.fil.storlek,
    };
    poster.iter().map(fil).collect()
}

#[cfg(test)]
mod tests {
    use karna::plan::Till;

    use super::*;

    #[test]
    fn hastigheten_raknas_pa_den_senaste_tiden() {
        let mut takt = Takt::default();
        assert_eq!(takt.under(HASTIGHET), None);
        let start = Instant::now();
        let vid = |s| start + Duration::from_secs(s);
        takt.mat(start, 0);
        assert_eq!(takt.under(HASTIGHET), None);
        for s in 1..=100 {
            takt.mat(
                vid(s),
                if s <= 90 {
                    s * 10
                } else {
                    900 + (s - 90) * 100
                },
            );
        }
        assert_eq!(takt.under(HASTIGHET), Some(100));
        assert_eq!(takt.under(KVAR), Some(25));
        assert!(takt.0.len() <= 62);
    }

    #[test]
    fn stegen_raknas_var_for_sig() {
        let foljare = Foljare::ny("s");
        let fil = |sokvag: &str, storlek| Aktuell {
            sokvag: sokvag.to_owned(),
            till: Till::Malet,
            byte: 0,
            storlek,
        };
        foljare.forbered(2);
        assert_eq!(foljare.lage().forlopp.steg, Steg::Forbereder);
        foljare.kopierar(vec![fil("a", 10), fil("b", 30), fil("mapp", 0)], 1);
        foljare.fil_klar();
        foljare.klart(Steg::Kopierar, 15, Some((1, 5)));
        let nu = foljare.lage().forlopp.clone();
        assert_eq!((nu.par, nu.steg), (2, Steg::Kopierar));
        assert_eq!(
            (nu.filer, nu.alla_filer, nu.byte, nu.alla_byte),
            (1, 2, 15, 40)
        );
        assert_eq!(
            nu.fil,
            Some(Aktuell {
                byte: 5,
                ..fil("b", 30)
            })
        );
        foljare.klart(Steg::Verifierar, 3, Some((0, 3)));
        let nu = foljare.lage().forlopp.clone();
        assert_eq!((nu.steg, nu.filer, nu.byte), (Steg::Verifierar, 0, 3));
        assert_eq!(nu.alla_filer, 2);
    }
}
