//! Varningar och förslag om vilken version som troligen är bäst.
//!
//! Ändringsdatum avgör aldrig ett förslag. Är underlaget osäkert lämnas inget.

use crate::bild::Bildinfo;
use crate::compare::{Par, Sida, Skillnad};
use crate::datum::{orimlig, stammer_med_mapp, Fotodatum, Orimlig, Tidpunkt};
use crate::kalla::Tid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Varning {
    /// Den viktigaste varningen.
    GiltigtFotodatumBaraPa(Sida),
    /// Fotodatumet saknas eller går inte att lita på.
    Fotodatum(Sida, Fotodatum),
    AvvikerFranMapp(Sida, Tidpunkt),
    Andringstid(Sida, Orimlig),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Forslag {
    Bast(Sida, Skal),
    KanInteAvgoras(Osakert),
}

/// Varför en version troligen är bäst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skal {
    /// `mappen_stammer` när datumet dessutom stämmer med mappens namn.
    GiltigtFotodatum {
        mappen_stammer: bool,
    },
    FotodatumStammerMedMapp,
    HelBild,
}

/// Varför det inte går att avgöra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Osakert {
    LikaInnehall,
    BildernaSkiljer,
    BadaTrasiga,
    IngetGiltigtFotodatum,
    SammaFotodatum,
    OlikaFotodatum,
    FotodatumAvvikerFranMapp,
    IngenBild,
    OkandBilddata,
    KundeInteLasas,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bedomning {
    pub varningar: Vec<Varning>,
    pub forslag: Forslag,
}

pub fn bedom(par: &Par, skillnad: &Skillnad, bild: Option<&[Bildinfo; 2]>, nu: Tid) -> Bedomning {
    let foto = bild.map(|[a, b]| {
        [
            (Sida::A, &par.a, &a.fotodatum),
            (Sida::B, &par.b, &b.fotodatum),
        ]
    });
    // Per sida: ett giltigt fotodatum, och om det stämmer med mappens namn.
    let giltiga = foto.map(|sidor| {
        sidor.map(|(_, fil, foto)| {
            let tid = foto.giltigt()?;
            Some((tid, stammer_med_mapp(tid, &fil.sokvag)))
        })
    });

    let mut varningar = Vec::new();
    match giltiga {
        Some([Some(_), None]) => varningar.push(Varning::GiltigtFotodatumBaraPa(Sida::A)),
        Some([None, Some(_)]) => varningar.push(Varning::GiltigtFotodatumBaraPa(Sida::B)),
        _ => {}
    }
    for (sida, fil, foto) in foto.into_iter().flatten() {
        match foto.giltigt() {
            None => varningar.push(Varning::Fotodatum(sida, foto.clone())),
            Some(tid) if stammer_med_mapp(tid, &fil.sokvag) == Some(false) => {
                varningar.push(Varning::AvvikerFranMapp(sida, tid));
            }
            Some(_) => {}
        }
    }
    for (sida, fil) in [(Sida::A, &par.a), (Sida::B, &par.b)] {
        if let Some(fel) = orimlig(fil.andrad, nu) {
            varningar.push(Varning::Andringstid(sida, fel));
        }
    }
    Bedomning {
        varningar,
        forslag: forslag(skillnad, giltiga),
    }
}

/// Fotodatumet, och om det stämmer med mappens namn när det har ett datum.
type Giltigt = Option<(Tidpunkt, Option<bool>)>;

fn forslag(skillnad: &Skillnad, giltiga: Option<[Giltigt; 2]>) -> Forslag {
    use Forslag::{Bast, KanInteAvgoras};
    match skillnad {
        Skillnad::BaraDatum { .. } => return KanInteAvgoras(Osakert::LikaInnehall),
        Skillnad::KundeInteLasas { .. } => return KanInteAvgoras(Osakert::KundeInteLasas),
        Skillnad::OkandBilddata { .. } => return KanInteAvgoras(Osakert::OkandBilddata),
        Skillnad::Innehall { .. } | Skillnad::BaraBildinformation => {}
    }
    let Some([a, b]) = giltiga else {
        return KanInteAvgoras(Osakert::IngenBild);
    };
    if let Skillnad::Innehall { trasig } = skillnad {
        return match trasig[..] {
            // Den hela bilden får inte sakna ett datum som den trasiga har.
            [Sida::A] if b.is_some() || a.is_none() => Bast(Sida::B, Skal::HelBild),
            [Sida::B] if a.is_some() || b.is_none() => Bast(Sida::A, Skal::HelBild),
            [_, _] => KanInteAvgoras(Osakert::BadaTrasiga),
            _ => KanInteAvgoras(Osakert::BildernaSkiljer),
        };
    }
    let ensamt = |sida, mapp: Option<bool>| match mapp {
        Some(false) => KanInteAvgoras(Osakert::FotodatumAvvikerFranMapp),
        _ => Bast(
            sida,
            Skal::GiltigtFotodatum {
                mappen_stammer: mapp.is_some(),
            },
        ),
    };
    match (a, b) {
        (None, None) => KanInteAvgoras(Osakert::IngetGiltigtFotodatum),
        (Some((_, mapp)), None) => ensamt(Sida::A, mapp),
        (None, Some((_, mapp))) => ensamt(Sida::B, mapp),
        (Some((a, _)), Some((b, _))) if a == b => KanInteAvgoras(Osakert::SammaFotodatum),
        (Some((_, Some(true))), Some((_, Some(false)))) => {
            Bast(Sida::A, Skal::FotodatumStammerMedMapp)
        }
        (Some((_, Some(false))), Some((_, Some(true)))) => {
            Bast(Sida::B, Skal::FotodatumStammerMedMapp)
        }
        _ => KanInteAvgoras(Osakert::OlikaFotodatum),
    }
}
