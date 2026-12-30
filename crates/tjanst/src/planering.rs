//! Gör en plan av det som användaren har markerat.
//!
//! Inget kopieras här. Planen utförs av `kopiera`, som jämförelsen inte beror
//! på.

use std::path::{Path, PathBuf};

use karna::kalla::{Diskkalla, Overlapp};
use karna::plan::{halvfardig, Filuppgift, Plan, Planpost, Rot, Till};
use karna::text::Text;
use serde::Deserialize;

use crate::granskning::{Kategori, Rad, Version};
use crate::korning::{Svar, Utfall};
use crate::lager::Lager;
use crate::profil::Mappar;

/// En markerad rad i resultatet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Val {
    pub rad: usize,
    pub till: Till,
}

/// Planen för ett par, om användaren har slagit på kopiering för det.
pub fn tillaten_plan(
    svar: &Svar,
    lager: &Lager,
    par: usize,
    val: &[Val],
) -> Result<(Plan, Mappar), Text> {
    let plan = plan(svar, par, val)?;
    Ok((plan, tillatna(svar, lager, par)?))
}

fn tillatna(svar: &Svar, lager: &Lager, par: usize) -> Result<Mappar, Text> {
    let mappar = svar.profil.par[par].clone();
    if !lager.tillatet(&mappar).kopiering {
        return Err(Text::ny(
            "Kopiering är avstängd för de här mapparna",
            "Copying is turned off for these folders",
        ));
    }
    Ok(mappar)
}

/// Filerna som ska till papperskorgen, om användaren har tillåtit det. `till`
/// är här sidan som filen ligger på.
pub fn tillaten_flytt(
    svar: &Svar,
    lager: &Lager,
    par: usize,
    val: &[Val],
) -> Result<(Plan, Mappar), Text> {
    let plan = gor_plan(svar, par, val, flyttpost)?;
    let mappar = svar.profil.par[par].clone();
    if !lager.tillatet(&mappar).papperskorg {
        return Err(Text::ny(
            "Papperskorgen är avstängd för de här mapparna",
            "The recycle bin is turned off for these folders",
        ));
    }
    Ok((plan, mappar))
}

/// Filerna beskrivs som de såg ut i jämförelsen, så att kopieringen
/// märker om något har ändrats sedan dess.
pub fn plan(svar: &Svar, par: usize, val: &[Val]) -> Result<Plan, Text> {
    gor_plan(svar, par, val, kopieringspost)
}

fn gor_plan(
    svar: &Svar,
    par: usize,
    val: &[Val],
    post: fn(&Rad, Till) -> Result<Planpost, Text>,
) -> Result<Plan, Text> {
    let saknas = || {
        Text::ny(
            "Filen finns inte i resultatet",
            "The file is not in the result",
        )
    };
    let par = svar.par.get(par).ok_or_else(saknas)?;
    let (Utfall::Klar(s), Some((a, b))) = (&par.utfall, &par.mappar) else {
        return Err(saknas());
    };
    if a.overlapp(b) != Overlapp::Inget {
        return Err(Text::ny(
            "Filerna kan inte ändras när den ena mappen ligger i den andra",
            "Files cannot be changed when one folder is inside the other",
        ));
    }
    if val.is_empty() {
        return Err(Text::ny("Inget är markerat", "Nothing is marked"));
    }
    let poster = val
        .iter()
        .map(|val| post(&s.rad(val.rad).ok_or_else(saknas)?, val.till))
        .collect::<Result<_, _>>()?;
    Ok(Plan {
        kalla: rot(a),
        mal: rot(b),
        poster,
    })
}

/// Om raden fortfarande är det som `post` skulle kopiera.
pub(crate) fn ar_kvar(rad: &Rad, post: &Planpost) -> bool {
    kopieringspost(rad, post.till).is_ok_and(|nu| nu == *post)
}

pub(crate) fn kan_kopieras(rad: &Rad, till: Till) -> bool {
    kopieringspost(rad, till).is_ok()
}

fn kopieringspost(rad: &Rad, till: Till) -> Result<Planpost, Text> {
    if rad.kategori == Kategori::Lika {
        return Err(Text::ny(
            "Filerna ser likadana ut, så det finns inget att kopiera",
            "The files look the same, so there is nothing to copy",
        ));
    }
    let halv = |v: &Version| {
        let namn = v.plats.file_name().and_then(|namn| namn.to_str());
        namn.and_then(halvfardig).is_some()
    };
    if [&rad.a, &rad.b].into_iter().flatten().any(halv) {
        return Err(Text::ny(
            "Filen är en halvfärdig kopia från ett avbrott. Lägg den i papperskorgen",
            "The file is an unfinished copy from an interruption. Put it in the recycle bin",
        ));
    }
    post(rad, till)
}

fn flyttpost(rad: &Rad, till: Till) -> Result<Planpost, Text> {
    if rad.mapp {
        return Err(Text::ny(
            "En tom mapp kan inte läggas i papperskorgen",
            "An empty folder cannot be put in the recycle bin",
        ));
    }
    Ok(Planpost {
        till,
        ersatter: None,
        ..post(rad, till.andra())?
    })
}

fn post(rad: &Rad, till: Till) -> Result<Planpost, Text> {
    if let Some(nekas) = &rad.nekas {
        return Err(nekas.clone());
    }
    let (fran, mot) = match till {
        Till::Malet => (&rad.a, &rad.b),
        Till::Kallan => (&rad.b, &rad.a),
    };
    let uppgift = |version: &Version| {
        Some(Filuppgift {
            storlek: version.storlek?,
            andrad: version.tid?.0,
        })
    };
    let hitta = || {
        let fran = fran.as_ref()?;
        Some(Planpost {
            sokvag: fran.plats.to_str()?.to_owned(),
            till,
            fil: match rad.mapp {
                true => Filuppgift::default(),
                false => uppgift(fran)?,
            },
            mapp: rad.mapp,
            ersatter: match mot {
                Some(mot) => Some(uppgift(mot)?),
                None => None,
            },
        })
    };
    hitta().ok_or_else(|| {
        Text::ny(
            "Filen finns inte på den sidan",
            "The file is not on that side",
        )
    })
}

/// Källan och målet i ett par som är jämfört.
pub fn rotter(svar: &Svar, par: usize) -> Option<[Rot; 2]> {
    let (a, b) = svar.par.get(par)?.mappar.as_ref()?;
    Some([rot(a), rot(b)])
}

fn rot(sida: &Diskkalla) -> Rot {
    // Utan avslutande snedstreck.
    let sokvag: PathBuf = sida.vanlig_sokvag(Path::new("")).components().collect();
    Rot {
        sokvag: sokvag.display().to_string(),
        volym: sida.volym(),
    }
}
