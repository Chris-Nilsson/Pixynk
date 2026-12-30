//! Datum ur bilder, mappnamn och filtider.

use std::path::Path;

use crate::kalla::Tid;

/// Dagar från 1601-01-01, där Windows tideräkning börjar.
pub type Dag = i64;

const DYGN: u64 = 24 * 3600 * Tid::SEKUND;

/// Ett fotodatum som går att lita på.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tidpunkt {
    pub ar: u16,
    pub manad: u8,
    pub dag: u8,
    pub timme: u8,
    pub minut: u8,
    pub sekund: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fotodatum {
    Giltigt(Tidpunkt),
    Saknas,
    /// Texten som den står i bilden.
    Ogiltigt(String),
    /// Ett datum som kameror använder när klockan inte är ställd.
    Grundvarde(Tidpunkt),
    Framtid(Tidpunkt),
}

impl Fotodatum {
    pub fn tolka(text: Option<&str>, nu: Tid) -> Self {
        let text = text.unwrap_or("").trim_matches(['\0', ' ']);
        if !text.chars().any(|t| t.is_ascii_digit() && t != '0') {
            // Tomt, bara skiljetecken eller bara nollor.
            return Self::Saknas;
        }
        let Some(tid) = tidpunkt(text) else {
            return Self::Ogiltigt(text.to_owned());
        };
        if tid.dagnummer() > dag(nu) + 1 {
            Self::Framtid(tid)
        } else if matches!(tid.ar, 1970 | 1980 | 2000)
            && (tid.manad, tid.dag, tid.timme, tid.minut) == (1, 1, 0, 0)
        {
            Self::Grundvarde(tid)
        } else {
            Self::Giltigt(tid)
        }
    }

    pub fn giltigt(&self) -> Option<Tidpunkt> {
        match self {
            Self::Giltigt(tid) => Some(*tid),
            _ => None,
        }
    }
}

impl Tidpunkt {
    pub fn dagnummer(self) -> Dag {
        dagnummer(self.ar.into(), self.manad.into(), self.dag.into())
    }
}

/// Bara formen `2006:07:28 18:00:00` godkänns, eventuellt följd av delar av
/// en sekund eller en tidszon.
fn tidpunkt(text: &str) -> Option<Tidpunkt> {
    let byte = text.as_bytes();
    if byte.len() < 19 || !text.is_ascii() {
        return None;
    }
    for (plats, tecken) in [(4, b':'), (7, b':'), (10, b' '), (13, b':'), (16, b':')] {
        if byte[plats] != tecken {
            return None;
        }
    }
    if !matches!(byte.get(19), None | Some(b'.' | b'+' | b'-' | b'Z')) {
        return None;
    }
    let ar = tal(&text[..4])?;
    let [manad, dag, timme, minut, sekund] =
        [5, 8, 11, 14, 17].map(|i| tal(&text[i..i + 2]).and_then(|t| u8::try_from(t).ok()));
    let tid = Tidpunkt {
        ar,
        manad: manad?,
        dag: dag?,
        timme: timme?,
        minut: minut?,
        sekund: sekund?,
    };
    // Fotografiet är från 1826. Skannade bilder kan vara gamla.
    let rimlig = tid.ar >= 1826
        && finns(tid.ar.into(), tid.manad.into(), tid.dag.into())
        && tid.timme < 24
        && tid.minut < 60
        && tid.sekund < 60;
    rimlig.then_some(tid)
}

fn tal(text: &str) -> Option<u16> {
    text.bytes()
        .all(|t| t.is_ascii_digit())
        .then(|| text.parse().ok())?
}

pub fn dag(tid: Tid) -> Dag {
    (tid.0 / DYGN) as Dag
}

/// Orimlig tid för en fil: före 1980 eller i framtiden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orimlig {
    FranFore1980,
    Framtid,
}

pub fn orimlig(andrad: Tid, nu: Tid) -> Option<Orimlig> {
    if dag(andrad) < dagnummer(1980, 1, 1) {
        Some(Orimlig::FranFore1980)
    } else if dag(andrad) > dag(nu) + 1 {
        Some(Orimlig::Framtid)
    } else {
        None
    }
}

/// Så många dagar får ett foto ligga utanför mappens datum.
const MARGINAL: Dag = 31;

/// Om fotodatumet stämmer med datumet i mappens namn. `None` om ingen mapp i
/// sökvägen har ett datum.
pub fn stammer_med_mapp(foto: Tidpunkt, fil: &Path) -> Option<bool> {
    let (forsta, sista) = fil
        .ancestors()
        .skip(1)
        .find_map(|mapp| mappdatum(mapp.file_name()?.to_str()?))?;
    Some((forsta - MARGINAL..=sista + MARGINAL).contains(&foto.dagnummer()))
}

/// Första och sista dagen i namn som `2006`, `2006-07`, `2006-07-28`,
/// `2006-07-28_30` och `2006-07-28_08-02 Semester`.
fn mappdatum(namn: &str) -> Option<(Dag, Dag)> {
    let mut slut = namn
        .find(|t: char| !t.is_ascii_digit() && t != '-' && t != '_')
        .unwrap_or(namn.len());
    // Bindestrecket i `2006 - Semester` hör inte till datumet.
    slut = namn[..slut].trim_end_matches(['-', '_']).len();
    if namn[slut..].starts_with(char::is_alphanumeric) {
        return None;
    }
    let (borjan, till) = match namn[..slut].split_once('_') {
        Some((borjan, till)) => (borjan, Some(till)),
        None => (&namn[..slut], None),
    };
    let delar = heltal(borjan)?;
    let ar = *delar.first()?;
    if borjan.split('-').next()?.len() != 4 || !(1826..=2200).contains(&ar) {
        return None;
    }
    let (forsta, sista) = match delar[..] {
        [ar] => (dagnummer(ar, 1, 1), dagnummer(ar, 12, 31)),
        [ar, manad] if finns(ar, manad, 1) => (
            dagnummer(ar, manad, 1),
            dagnummer(ar, manad, dagar_i(ar, manad)),
        ),
        [ar, manad, dag] if finns(ar, manad, dag) => {
            let forsta = dagnummer(ar, manad, dag);
            (forsta, forsta)
        }
        _ => return None,
    };
    let till = match (&delar[..], till.and_then(heltal).as_deref()) {
        (&[ar, manad, _], Some(&[dag])) => Some((ar, manad, dag)),
        (&[ar, ..], Some(&[manad, dag])) => Some((ar, manad, dag)),
        (_, Some(&[ar, manad, dag])) => Some((ar, manad, dag)),
        _ => None,
    };
    let sista = till
        .filter(|&(ar, manad, dag)| finns(ar, manad, dag))
        .map_or(sista, |(ar, manad, dag)| {
            dagnummer(ar, manad, dag).max(sista)
        });
    Some((forsta, sista))
}

fn heltal(text: &str) -> Option<Vec<i64>> {
    text.split('-').map(|del| del.parse().ok()).collect()
}

fn skottar(ar: i64) -> bool {
    ar % 4 == 0 && (ar % 100 != 0 || ar % 400 == 0)
}

fn dagar_i(ar: i64, manad: i64) -> i64 {
    match manad {
        2 if skottar(ar) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn finns(ar: i64, manad: i64, dag: i64) -> bool {
    (1..=12).contains(&manad) && (1..=dagar_i(ar, manad)).contains(&dag)
}

/// Datumet måste finnas i kalendern.
fn dagnummer(ar: i64, manad: i64, dag: i64) -> Dag {
    let hela = ar - 1;
    let fore_aret = hela * 365 + hela / 4 - hela / 100 + hela / 400;
    let i_aret: i64 = (1..manad).map(|m| dagar_i(ar, m)).sum();
    // 1601-01-01 är dag noll.
    fore_aret + i_aret + dag - 1 - 584_388
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-26.
    fn nu() -> Tid {
        Tid(dagnummer(2026, 12, 26) as u64 * DYGN)
    }

    fn tolka(text: &str) -> Fotodatum {
        Fotodatum::tolka(Some(text), nu())
    }

    #[test]
    fn dagar_raknas_ratt() {
        assert_eq!(dagnummer(1601, 1, 1), 0);
        assert_eq!(dagnummer(1970, 1, 1), 134_774);
        assert_eq!(dagnummer(2000, 3, 1) - dagnummer(2000, 2, 28), 2);
        assert_eq!(dagnummer(2100, 3, 1) - dagnummer(2100, 2, 28), 1);
    }

    #[test]
    fn giltiga_fotodatum() {
        for text in [
            "2006:07:28 18:00:00",
            "2006:07:28 18:00:00\0",
            "2006:07:28 18:00:00.25",
            "2006:07:28 18:00:00+02:00",
        ] {
            let tid = tolka(text).giltigt().unwrap();
            assert_eq!((tid.ar, tid.manad, tid.dag, tid.timme), (2006, 7, 28, 18));
        }
        // En riktig nyårsbild är inte ett grundvärde.
        assert!(tolka("2005:01:01 00:00:10").giltigt().is_some());
        assert!(tolka("1938:06:01 12:00:00").giltigt().is_some());
    }

    #[test]
    fn fotodatum_som_inte_gar_att_lita_pa() {
        for text in ["", "    :  :     :  :  ", "0000:00:00 00:00:00"] {
            assert_eq!(tolka(text), Fotodatum::Saknas, "{text}");
        }
        assert_eq!(Fotodatum::tolka(None, nu()), Fotodatum::Saknas);
        for text in [
            "2000.01.01  00:00:00",
            "2006:02:30 12:00:00",
            "2006:07:28 25:00:00",
            "2006:07:28",
            "2006-07-28 18:00:00",
            "åäö 2006:07:28 18:00",
        ] {
            assert_eq!(tolka(text), Fotodatum::Ogiltigt(text.to_owned()));
        }
        assert!(matches!(
            tolka("2000:01:01 00:00:00"),
            Fotodatum::Grundvarde(_)
        ));
        assert!(matches!(
            tolka("2084:12:31 00:00:00"),
            Fotodatum::Framtid(_)
        ));
    }

    #[test]
    fn mappar_med_datum() {
        let dagar = |a: (i64, i64, i64), b: (i64, i64, i64)| {
            Some((dagnummer(a.0, a.1, a.2), dagnummer(b.0, b.1, b.2)))
        };
        for (namn, vantat) in [
            ("2006", dagar((2006, 1, 1), (2006, 12, 31))),
            ("2006 - Semester", dagar((2006, 1, 1), (2006, 12, 31))),
            ("2006-02", dagar((2006, 2, 1), (2006, 2, 28))),
            ("2006-07-28_30", dagar((2006, 7, 28), (2006, 7, 30))),
            (
                "2010-02-06_07 Barnen leker hemma",
                dagar((2010, 2, 6), (2010, 2, 7)),
            ),
            ("2006-07-28_08-02 Resa", dagar((2006, 7, 28), (2006, 8, 2))),
            ("2006-12-30_2007-01-02", dagar((2006, 12, 30), (2007, 1, 2))),
            ("Familjebilder", None),
            ("2006-13-01", None),
            ("20060728", None),
            ("1080p", None),
            ("2000talet", None),
            ("Öland 2006", None),
            ("", None),
            ("-", None),
        ] {
            assert_eq!(mappdatum(namn), vantat, "{namn}");
        }
    }

    #[test]
    fn narmaste_mapp_med_datum_avgor() {
        let foto = tolka("2006:07:28 18:00:00").giltigt().unwrap();
        let stammer = |fil: &str| stammer_med_mapp(foto, Path::new(fil));
        assert_eq!(stammer("2006\\2006-07-28_30\\a.jpg"), Some(true));
        assert_eq!(
            stammer("2006\\2006-07-28_30\\[Originals]\\a.jpg"),
            Some(true)
        );
        assert_eq!(stammer("2006\\2006-12-24\\a.jpg"), Some(false));
        assert_eq!(stammer("2006\\Blandat\\a.jpg"), Some(true));
        assert_eq!(stammer("Blandat\\2006.jpg"), None);
    }
}
