//! Ångrar en klar kopiering. Kopian flyttas till papperskorgen, och en fil
//! som ersattes flyttas tillbaka.
//!
//! Kopian rörs bara om den är orörd sedan kopieringen och originalet finns
//! kvar med samma innehåll. Annars kan den vara det enda som finns.

use std::collections::BTreeSet;
use std::path::Path;

use karna::filter::ar_korg;
use karna::kalla::{Diskkalla, Typ};
use karna::plan::Till;
use karna::skriv;
use karna::text::Text;

use crate::kontroll::{hela, Granser, Hinder, Mappar, Villkor};
use crate::kopiering::{summatext, summor, Framsteg};
use crate::korgfiler::Orsak;
use crate::papperskorg::i_korgen;
use crate::rapport::{Fil, Rad, Rapport, Slag, Utfall};
use crate::tillfalle::{sida, Tillfalle};
use crate::{flytta, radera};

/// Ångrar filerna med de här numren i en kopiering, utom dem som redan är
/// ångrade eller aldrig blev klara.
pub fn angra(
    rapport: &Rapport,
    nr: &[usize],
    granser: &Granser,
    villkor: &Villkor,
    loggmapp: &Path,
    fortsatt: &dyn Fn(Framsteg) -> bool,
) -> Result<Rapport, Vec<Hinder>> {
    let nr: BTreeSet<_> = nr.iter().collect();
    // En kopia som aldrig blev verifierad har ingen summa. Den jämförs i
    // stället med originalet.
    let filer: Vec<(&Fil, Option<&str>)> = nr
        .into_iter()
        .filter(|nr| !rapport.angrade.contains(nr))
        .filter_map(|nr| {
            let fil = (rapport.filer.get(*nr)).filter(|fil| fil.klar() || fil.overifierad())?;
            let summa = fil.utfall.as_ref()?.summa.as_deref();
            match (fil.mapp, summa, fil.overifierad()) {
                (true, _, _) => Some((fil, None)),
                (false, Some(summa), _) => Some((fil, Some(summa))),
                (false, None, true) => Some((fil, None)),
                (false, None, false) => None,
            }
        })
        .collect();
    if !rapport.slag.kan_angras() || filer.is_empty() {
        return Err(hela(Text::ny(
            "Det finns inget att ångra",
            "There is nothing to undo",
        )));
    }
    let rotter = [&rapport.kalla, &rapport.mal].map(Path::new);
    let mappar = Mappar::oppna(rotter, granser, villkor)?;
    mappar.far_anvandas(villkor, |_| true)?;
    mappar.samma_diskar(rapport.volymer)?;

    let rader = filer.iter().map(|(fil, _)| Rad::Fil {
        sokvag: fil.sokvag.clone(),
        till: fil.till,
        storlek: fil.storlek,
        ersatter: fil.ersatter,
        fran: None,
        mapp: fil.mapp,
    });
    let av = Some(&*rapport.tid);
    let mut nu = Tillfalle::borja(loggmapp, &mappar, Slag::Angring, av, rader.collect())?;
    let angrade: Vec<_> = filer
        .iter()
        .filter(|(fil, _)| !fil.mapp)
        .map(|(fil, _)| (fil.till, &*fil.sokvag, Orsak::Angrad))
        .collect();
    let korgar = nu.korgar(&mappar, &angrade)?;
    let tid = nu.tid.clone();
    let storlekar: Vec<_> = filer.iter().map(|(fil, _)| fil.storlek).collect();
    let svar = nu.kor_och_las(&mappar, &storlekar, 2, fortsatt, |nr, folj| {
        let (fil, summa) = filer[nr];
        if fil.mapp {
            return Utfall {
                fel: mapp(&mappar, rapport, fil).err(),
                undanlagd: None,
                summa: None,
                overifierad: false,
            };
        }
        let svar = match &korgar[sida(fil.till)] {
            Some(korg) => en(&mappar, fil, summa, &rapport.tid, korg, &tid, folj),
            None => Err(borta()),
        };
        let (fel, undanlagd) = match svar {
            Ok(plats) => (None, Some(plats)),
            Err(fel) => (Some(fel), None),
        };
        Utfall {
            fel,
            undanlagd,
            summa: None,
            overifierad: false,
        }
    });
    stada_mappar(rapport, &svar, &mappar);
    Ok(svar)
}

/// Tar bort mapparna som skapades för filerna som nu är ångrade, om de är tomma.
fn stada_mappar(rapport: &Rapport, angring: &Rapport, mappar: &Mappar) {
    for till in [Till::Malet, Till::Kallan] {
        let angrade: BTreeSet<&Path> = (angring.filer.iter())
            .filter(|fil| fil.till == till && fil.klar())
            .flat_map(|fil| Path::new(&fil.sokvag).ancestors().skip(1))
            .collect();
        let nya: Vec<_> = (rapport.nya_mappar.iter())
            .filter(|(sida, _)| *sida == till)
            .map(|(_, mapp)| Path::new(mapp))
            .filter(|mapp| angrade.contains(mapp))
            .collect();
        radera::stada_nya(mappar.sida(till), &nya);
    }
}

/// Tar bort en mapp som kopieringen skapade, om den fortfarande är tom.
fn mapp(mappar: &Mappar, rapport: &Rapport, fil: &Fil) -> Result<(), Text> {
    let skapad = (rapport.nya_mappar.iter())
        .any(|(till, sokvag)| (*till, sokvag) == (fil.till, &fil.sokvag));
    if skapad && radera::tom_mapp(mappar.sida(fil.till), Path::new(&fil.sokvag)) {
        return Ok(());
    }
    Err(Text::ny(
        "Mappen är inte tom längre, så den får vara kvar",
        "The folder is no longer empty, so it stays",
    ))
}

fn borta() -> Text {
    Text::ny(
        "Kopian finns inte längre, så det finns inget att ångra",
        "The copy no longer exists, so there is nothing to undo",
    )
}

/// Ångrar en fil och ger platsen i papperskorgen där kopian hamnade.
fn en(
    mappar: &Mappar,
    fil: &Fil,
    summa: Option<&str>,
    gammal_tid: &str,
    korg: &Diskkalla,
    tid: &str,
    last: &dyn Fn(u64) -> bool,
) -> Result<String, Text> {
    let sokvag = Path::new(&fil.sokvag);
    let mal = mappar.sida(fil.till);
    let kalla = mappar.sida(fil.till.andra());
    let uppgift = |sida: &Diskkalla| sida.uppgift(sokvag).map_err(|e| e.0);
    if uppgift(mal)?.is_none() {
        return Err(borta());
    }
    let ersatt = match fil.ersatter {
        true => Some(ersatt(fil, gammal_tid)?),
        false => None,
    };
    if !matches!(
        uppgift(kalla)?,
        Some(Typ::Fil {
            bara_i_molnet: false,
            ..
        })
    ) {
        return Err(enda());
    }
    let [original, kopia] = summor([(kalla, sokvag), (mal, sokvag)], last);
    let (original, kopia) = (summatext(&original?), summatext(&kopia?));
    match summa {
        Some(summa) if kopia != summa => {
            return Err(Text::ny(
                "Kopian har ändrats efter kopieringen, så den får vara kvar",
                "The copy has changed since it was made, so it stays",
            ));
        }
        Some(summa) if original != summa => return Err(enda()),
        // Bara en kopia med samma innehåll som originalet flyttas.
        None if kopia != original => {
            return Err(Text::ny(
                "Kopian och originalet har inte samma innehåll, så kopian får vara kvar",
                "The copy and the original do not have the same content, so the copy stays",
            ));
        }
        _ => {}
    }

    let i_korgen = i_korgen(tid, &fil.sokvag);
    match ersatt {
        Some((korg_da, plats)) => byt(mal, sokvag, (korg, &i_korgen), (&korg_da, &plats))?,
        None => flytta::fil(mal, sokvag, korg, &i_korgen)?,
    }
    Ok(korg.vanlig_sokvag(&i_korgen).display().to_string())
}

/// Flyttar filen på `sokvag` till papperskorgen och lägger en äldre fil därifrån
/// på platsen. Går det inte ligger den första filen kvar.
pub(crate) fn byt(
    mal: &Diskkalla,
    sokvag: &Path,
    (korg, i_korgen): (&Diskkalla, &Path),
    (korg_da, aldre): (&Diskkalla, &Path),
) -> Result<(), Text> {
    flytta::fil(mal, sokvag, korg, i_korgen)?;
    if let Err(fel) = flytta::fil(korg_da, aldre, mal, sokvag) {
        // Hellre den nya filen kvar än en tom plats.
        let tillbaka = flytta::fil(korg, i_korgen, mal, sokvag);
        return Err(Text::av(|s| {
            let fel = fel.pa(s);
            match tillbaka {
                Ok(()) => skriv!(
                    s,
                    "Den ersatta filen kunde inte läggas tillbaka, så inget har ändrats. {fel}",
                    "The replaced file could not be put back, so nothing was changed. {fel}"
                ),
                Err(_) => skriv!(
                    s,
                    "Den ersatta filen kunde inte läggas tillbaka. Den nya filen ligger i papperskorgen. {fel}",
                    "The replaced file could not be put back. The new file is in the recycle bin. {fel}"
                ),
            }
        }));
    }
    radera::stada(korg_da, aldre);
    Ok(())
}

fn enda() -> Text {
    Text::ny(
        "Originalet saknas eller har ändrats, så kopian får vara kvar",
        "The original is missing or has changed, so the copy stays",
    )
}

/// Var filen som ersattes ligger: papperskorgen och platsen i den.
fn ersatt(fil: &Fil, tid: &str) -> Result<(Diskkalla, std::path::PathBuf), Text> {
    let saknas = || {
        Text::ny(
            "Den ersatta filen finns inte kvar i papperskorgen, så kopian får vara kvar",
            "The replaced file is no longer in the recycle bin, so the copy stays",
        )
    };
    let i_korgen = i_korgen(tid, &fil.sokvag);
    let undanlagd = fil.utfall.as_ref().and_then(|u| u.undanlagd.as_deref());
    let undanlagd = Path::new(undanlagd.ok_or_else(saknas)?);
    let korg = (undanlagd.ancestors())
        .nth(i_korgen.components().count())
        .filter(|korg| korg.join(&i_korgen) == undanlagd)
        .filter(|korg| {
            let namn = korg.file_name().unwrap_or_default();
            ar_korg(&namn.to_string_lossy())
        })
        .and_then(|korg| Diskkalla::ny(korg).ok())
        .ok_or_else(saknas)?;
    match korg.uppgift(&i_korgen) {
        Ok(Some(Typ::Fil { .. })) => Ok((korg, i_korgen)),
        _ => Err(saknas()),
    }
}
