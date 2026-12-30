//! Ett tillfälle då filer kopieras, flyttas eller raderas. Tiden ger namn åt
//! rapporten, historiken och mappen i papperskorgen.

use std::cell::Cell;
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime};

use karna::kalla::{namnnyckel, Diskkalla, Tid};
use karna::plan::Till;
use karna::text::Text;
use karna::{lokal_tid, skriv};

use crate::flytta;
use crate::kontroll::{hela, Hinder, Mappar};
use crate::kopiering::Framsteg;
use crate::korgfiler::{historikfil, skriv_historik, Orsak, Ursprung, HISTORIK};
use crate::logg::Logg;
use crate::rapport::{Rad, Rapport, Slag, Utfall, FORMAT};

/// Sekunder mellan år 1601 och 1970.
const EPOK: u64 = 11_644_473_600;

pub(crate) struct Tillfalle {
    pub tid: String,
    pub logg: Logg,
}

impl Tillfalle {
    /// Skriver rapportens början, innan något ändras.
    pub fn borja(
        loggmapp: &Path,
        mappar: &Mappar,
        slag: Slag,
        av: Option<&str>,
        filer: Vec<Rad>,
    ) -> Result<Self, Vec<Hinder>> {
        let tid = ledig_tid(loggmapp, mappar)?;
        let [kalla, mal] = &mappar.sidor;
        let start = Rad::Start {
            format: FORMAT,
            tid: tid.clone(),
            natverk: mappar.natverk.contains(&true),
            kalla: rot(kalla),
            mal: rot(mal),
            slag,
            av: av.map(str::to_owned),
            valda: mappar.valda.clone(),
            volymer: [kalla.volym(), mal.volym()],
        };
        Logg::ny(loggmapp, &tid, [kalla, mal])
            .and_then(|mut logg| {
                logg.skriv(std::iter::once(start).chain(filer).collect())?;
                Ok(logg)
            })
            .map(|logg| Self { tid, logg })
            .map_err(|e| {
                hela(Text::av(|s| {
                    skriv!(
                        s,
                        "Rapporten kunde inte skrivas: {e}",
                        "The report could not be written: {e}"
                    )
                }))
            })
    }

    /// Gör i ordning papperskorgarna för filerna som ska dit, och skriver
    /// varifrån de kommer. Går det inte händer inget mer.
    pub fn korgar(
        &mut self,
        mappar: &Mappar,
        filer: &[(Till, &str, Orsak)],
    ) -> Result<[Option<Diskkalla>; 2], Vec<Hinder>> {
        let mut korgar = [None, None];
        let svar = self.skapa_korgar(mappar, filer, &mut korgar);
        svar.map(|()| korgar).map_err(|orsak| {
            let _ = self.logg.skriv(vec![
                Rad::Meddelande {
                    text: orsak.clone(),
                },
                Rad::Slut { avbruten: true },
            ]);
            hela(orsak)
        })
    }

    fn skapa_korgar(
        &self,
        mappar: &Mappar,
        filer: &[(Till, &str, Orsak)],
        korgar: &mut [Option<Diskkalla>; 2],
    ) -> Result<(), Text> {
        let mut historik = [Vec::new(), Vec::new()];
        for &(till, sokvag, orsak) in filer {
            historik[sida(till)].push(Ursprung {
                rot: rot(mappar.sida(till)),
                sokvag: sokvag.to_owned(),
                orsak,
            });
        }
        for nr in 0..2 {
            if !historik[nr].is_empty() {
                korgar[nr] = Some(mappar.korgar[nr].skapa()?);
            }
        }
        // Ligger mapparna bredvid varandra har de samma papperskorg.
        if let [Some(a), Some(b)] = korgar {
            if a.innehaller(b) {
                let nyckel = |rad: &Ursprung| namnnyckel(rad.sokvag.as_ref());
                let platser: HashSet<_> = historik[0].iter().map(nyckel).collect();
                if historik[1].iter().any(|rad| platser.contains(&nyckel(rad))) {
                    return Err(Text::ny(
                        "Källa och Mål har samma papperskorg. Ta en sida i taget",
                        "Source and Target share a recycle bin. Do one side at a time",
                    ));
                }
                let andra = std::mem::take(&mut historik[1]);
                historik[0].extend(andra);
            }
        }
        for (korg, rader) in korgar.iter().zip(&historik) {
            let (Some(korg), false) = (korg, rader.is_empty()) else {
                continue;
            };
            flytta::mappar(korg, Path::new(HISTORIK))?;
            skriv_historik(korg, &self.tid, rader).map_err(|e| {
                Text::av(|s| {
                    skriv!(
                        s,
                        "Papperskorgens historik kunde inte skrivas: {e}",
                        "The history of the recycle bin could not be written: {e}"
                    )
                })
            })?;
        }
        Ok(())
    }

    /// Gör en fil i taget och skriver hur det gick, tills `fortsatt` svarar
    /// nej eller en mapp slutar svara. `gor` ger inget om användaren avbröt
    /// innan filen rördes.
    pub fn kor(
        mut self,
        mappar: &Mappar,
        antal: usize,
        fortsatt: &dyn Fn(Framsteg) -> bool,
        mut gor: impl FnMut(usize) -> Option<Utfall>,
    ) -> Rapport {
        let mut avbruten = false;
        for nr in 0..antal {
            if !mappar.svarar() {
                let text = Text::ny(
                    "En av mapparna slutade svara, så resten är orört",
                    "One of the folders stopped responding, so the rest is untouched",
                );
                let _ = self.logg.skriv(vec![Rad::Meddelande { text }]);
                avbruten = true;
                break;
            }
            let Some(utfall) = gor(nr) else {
                avbruten = true;
                break;
            };
            let mer = fortsatt(Framsteg::Verifierad(nr, utfall.fel.clone()));
            let _ = self.logg.skriv(vec![Rad::Utfall { nr, utfall }]);
            if !mer && nr + 1 < antal {
                avbruten = true;
                break;
            }
        }
        self.slut(avbruten, Vec::new())
    }

    /// Som `kor`, för filer som läses innan något görs med dem. `gor` berättar
    /// hur mycket som är läst av filens `exemplar`.
    pub fn kor_och_las(
        self,
        mappar: &Mappar,
        storlekar: &[u64],
        exemplar: u64,
        fortsatt: &dyn Fn(Framsteg) -> bool,
        mut gor: impl FnMut(usize, &dyn Fn(u64) -> bool) -> Utfall,
    ) -> Rapport {
        let mut klart = 0;
        self.kor(mappar, storlekar.len(), fortsatt, |nr| {
            let last = Cell::new(0);
            let avbrots = Cell::new(false);
            let utfall = gor(nr, &|antal| {
                last.set(last.get() + antal);
                let del = (last.get() / exemplar).min(storlekar[nr]);
                let mer = fortsatt(Framsteg::Verifierar {
                    byte: klart + del,
                    fil: (nr, del),
                });
                avbrots.set(avbrots.get() || !mer);
                mer
            });
            klart += storlekar[nr];
            (utfall.fel.is_none() || !avbrots.get()).then_some(utfall)
        })
    }

    pub fn slut(mut self, avbruten: bool, meddelanden: Vec<Text>) -> Rapport {
        let rader = meddelanden
            .into_iter()
            .map(|text| Rad::Meddelande { text })
            .chain([Rad::Slut { avbruten }]);
        let _ = self.logg.skriv(rader.collect());
        Rapport::ny(self.logg.rader).expect("raderna börjar med en start")
    }
}

/// De av mapparna som saknas på en sida, och de ovanför som också saknas.
pub(crate) fn nya_mappar<'a>(
    sida: &Diskkalla,
    mappar: impl Iterator<Item = &'a Path>,
) -> Result<Vec<String>, Text> {
    let mappar: BTreeSet<&Path> = mappar
        .flat_map(Path::ancestors)
        .filter(|mapp| *mapp != Path::new(""))
        .collect();
    let mut nya = Vec::new();
    for mapp in mappar {
        if sida.uppgift(mapp).map_err(|e| e.0)?.is_none() {
            nya.push(mapp.to_string_lossy().into_owned());
        }
    }
    Ok(nya)
}

/// Platsen i en lista med källan först.
pub(crate) fn sida(till: Till) -> usize {
    match till {
        Till::Kallan => 0,
        Till::Malet => 1,
    }
}

pub(crate) fn rot(sida: &Diskkalla) -> String {
    sida.vanlig_sokvag(Path::new("")).display().to_string()
}

/// En tid som inget annat tillfälle har. Väntar på nästa sekund om det behövs.
fn ledig_tid(loggmapp: &Path, mappar: &Mappar) -> Result<String, Vec<Hinder>> {
    for _ in 0..40 {
        let tid = nu();
        let mut upptagen = loggmapp.join(crate::rapport::filnamn(&tid)).exists();
        for plats in &mappar.korgar {
            if let Some(korg) = plats.finns().map_err(hela)? {
                for sokvag in [Path::new(&tid), &historikfil(&tid)] {
                    upptagen |= korg.uppgift(sokvag).map_err(|e| hela(e.0))?.is_some();
                }
            }
        }
        if !upptagen {
            return Ok(tid);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(hela(Text::ny(
        "Papperskorgen kan inte användas just nu. Försök igen",
        "The recycle bin cannot be used right now. Try again",
    )))
}

/// Klockan nu, i en form som fungerar i ett filnamn.
pub(crate) fn nu() -> String {
    let sekunder = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs());
    tidstext(Tid((sekunder + EPOK) * Tid::SEKUND)).unwrap_or_else(|| sekunder.to_string())
}

pub(crate) fn tidstext(tid: Tid) -> Option<String> {
    lokal_tid(tid).map(|t| {
        format!(
            "{:04}-{:02}-{:02} {:02}.{:02}.{:02}",
            t.ar, t.manad, t.dag, t.timme, t.minut, t.sekund
        )
    })
}

/// Om texten är en tid som `tidstext` har skrivit.
pub(crate) fn ar_tid(text: &str) -> bool {
    let monster = b"0000-00-00 00.00.00";
    text.len() == monster.len()
        && (text.bytes().zip(monster)).all(|(tecken, &m)| match m {
            b'0' => tecken.is_ascii_digit(),
            _ => tecken == m,
        })
}
