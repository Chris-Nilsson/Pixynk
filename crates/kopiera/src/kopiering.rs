//! Provkörning, kopiering och kontroll av resultatet.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc;
use std::thread;

use karna::inspect::{filsumma, Innehallsfel, Summa};
use karna::kalla::{namnnyckel, Diskkalla, Kalla, Typ};
use karna::plan::{halvfardig, Planpost, Till};
use karna::skriv;
use karna::text::Text;

use crate::flytta;
use crate::kontroll::{ar, hela, Forberedd, Hinder};
use crate::korgfiler::{skriv_historik, Orsak, Ursprung, HISTORIK};
use crate::papperskorg::{i_korgen, Korgplats};
use crate::rapport::{Rad, Rapport, Slag, Utfall};
use crate::rclone::{Besked, Jobb, Rclone, Svar};
use crate::tillfalle::{nu as klockan, nya_mappar, rot, sida, Tillfalle};

/// En plan som rclone har provkört utan att ändra något, med rätt resultat.
#[derive(Debug)]
pub struct Provkord {
    plan: Forberedd,
}

/// Vad som händer medan något görs. Filerna anges med sin plats i planen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Framsteg {
    /// Kopierade byte sammanlagt, och filen som kopieras med byte av den.
    Kopierar {
        byte: u64,
        fil: Option<(usize, u64)>,
    },
    Kopierad(usize),
    /// Något som rclone inte klarade.
    Fel(String),
    /// Verifierade byte sammanlagt, och filen som läses med byte av den.
    Verifierar {
        byte: u64,
        fil: (usize, u64),
    },
    /// Filen är klar, eller varför den inte blev det.
    Verifierad(usize, Option<Text>),
}

/// Berättar hur mycket som är läst.
struct Foljd<'a, L> {
    fil: L,
    last: &'a dyn Fn(u64),
}

impl<L: Read> Read for Foljd<'_, L> {
    fn read(&mut self, buffert: &mut [u8]) -> io::Result<usize> {
        let antal = self.fil.read(buffert)?;
        (self.last)(antal as u64);
        Ok(antal)
    }
}

impl Forberedd {
    /// Låter rclone visa vad det skulle göra. Allt måste stämma med planen.
    pub fn provkor(self, rclone: &Rclone) -> Result<Provkord, Vec<Hinder>> {
        for till in [Till::Malet, Till::Kallan] {
            let filer = self.namn(till, |_| true);
            let svarar = || self.mappar.svarar();
            if filer.is_empty() {
                continue;
            }
            let svar = rclone
                .kor(
                    &self.jobb(till, "provkörning", &filer, &svarar),
                    true,
                    &|_| true,
                )
                .map_err(hela)?;
            let vantat = Svar {
                // En fil vars namn skrivs med andra bokstäver ser rclone inte.
                // Den läggs i papperskorgen av Pixynk före kopieringen.
                undanlagda: self.namn(till, |p| {
                    p.ersatter.is_some() && self.annat_namn(p).is_none()
                }),
                kopierade: filer,
                ..Svar::default()
            };
            if svar != vantat {
                return Err(hela(Text::av(|s| {
                    skriv!(
                        s,
                        "Provkörningen stämde inte med planen. {}",
                        "The trial run did not match the plan. {}",
                        svar.fel.join(". ")
                    )
                })));
            }
        }
        Ok(Provkord { plan: self })
    }

    /// Filen som ska ersättas, om dess namn i målet skrivs med andra stora och
    /// små bokstäver än kopians. Windows ser samma fil, men rclone gör det inte.
    pub(crate) fn annat_namn(&self, post: &Planpost) -> Option<PathBuf> {
        if post.mapp || post.ersatter.is_none() {
            return None;
        }
        let (_, mal) = self.sidor(post.till);
        let plats = Path::new(&post.sokvag);
        let (mapp, namn) = (plats.parent()?, plats.file_name()?);
        let nyckel = namnnyckel(namn);
        let poster = mal.lista(mapp).ok()?;
        let gammal = poster
            .into_iter()
            .find(|p| p.namn != namn && namnnyckel(&p.namn) == nyckel)?;
        Some(mapp.join(gammal.namn))
    }

    fn namn(&self, till: Till, urval: impl Fn(&Planpost) -> bool) -> BTreeSet<String> {
        self.poster_till(till)
            .filter(|p| !p.mapp && urval(p))
            .map(|p| p.sokvag.replace('\\', "/"))
            .collect()
    }

    fn jobb<'a>(
        &self,
        till: Till,
        tid: &str,
        filer: &'a BTreeSet<String>,
        svarar: &'a dyn Fn() -> bool,
    ) -> Jobb<'a> {
        let (fran, mal) = self.sidor(till);
        let rot = |sida: &Diskkalla| sida.vanlig_sokvag(Path::new(""));
        Jobb {
            fran: rot(fran),
            undan: self.mappar.korg(till).korgens_sokvag().join(tid),
            till: rot(mal),
            filer,
            svarar,
        }
    }
}

impl Provkord {
    pub fn poster(&self) -> &[Planpost] {
        &self.plan.poster
    }

    /// Kopierar, läser kopiorna och jämför dem med originalen. Rapporten
    /// sparas också i `loggmapp`. `fortsatt` svarar nej för att avbryta, också
    /// medan kopiorna läses. Rapporten visar då vilka som inte är verifierade.
    pub fn kopiera(
        self,
        rclone: &Rclone,
        loggmapp: &Path,
        fortsatt: &dyn Fn(Framsteg) -> bool,
    ) -> Result<Rapport, Vec<Hinder>> {
        let _vaken = karna::Vaken::ny();
        let plan = self.plan;
        // Något kan ha ändrats medan användaren läste planen.
        plan.stammer()?;
        let filer = plan.poster.iter().map(|post| Rad::Fil {
            sokvag: post.sokvag.clone(),
            till: post.till,
            storlek: post.fil.storlek,
            ersatter: post.ersatter.is_some(),
            fran: None,
            mapp: post.mapp,
        });
        let nya = plan.nya_mappar().map_err(hela)?;
        let nya = (nya.into_iter()).map(|(till, sokvag)| Rad::NyMapp { sokvag, till });
        let mut nu = Tillfalle::borja(
            loggmapp,
            &plan.mappar,
            Slag::Kopiering,
            None,
            filer.chain(nya).collect(),
        )?;
        let ersatta: Vec<_> = (plan.poster.iter())
            .filter(|post| post.ersatter.is_some())
            .map(|post| (post.till, &*post.sokvag, Orsak::Ersatt))
            .collect();
        let korgar = nu.korgar(&plan.mappar, &ersatta)?;
        let mut fel = Vec::new();
        // Mapparna för de ersatta filerna skapas före rclone, som annars gör
        // det själv. Det har misslyckats på en NAS med felet att mappen redan
        // fanns, och då blev filen inte kopierad.
        for post in plan.poster.iter().filter(|post| post.ersatter.is_some()) {
            if let Some(korg) = &korgar[sida(post.till)] {
                let mapp = i_korgen(&nu.tid, &post.sokvag);
                if let Err(orsak) = flytta::mappar(korg, mapp.parent().unwrap_or(&mapp)) {
                    fel.push(orsak);
                }
            }
        }
        // Rclone skulle skriva över en fil med andra stora och små bokstäver i
        // namnet utan att spara den. Den läggs i papperskorgen först, på samma
        // plats som rclone lägger de andra.
        // Går det inte kopieras filen inte heller.
        let mut hoppa = BTreeSet::new();
        for post in &plan.poster {
            if let Some(gammal) = plan.annat_namn(post) {
                let (_, mal) = plan.sidor(post.till);
                let ny = i_korgen(&nu.tid, &post.sokvag);
                if let Err(orsak) = plan.mappar.korg(post.till).ta_emot(mal, &gammal, &ny) {
                    fel.push(orsak);
                    hoppa.insert(post.sokvag.replace('\\', "/"));
                }
            }
        }

        // Halvfärdiga kopior som fanns redan innan är inte den här kopieringens.
        let fanns: BTreeSet<(Till, PathBuf)> = [Till::Malet, Till::Kallan]
            .into_iter()
            .flat_map(|till| plan.halva(till).into_iter().map(move |halv| (till, halv)))
            .collect();
        // Härifrån kan filer ha ändrats, så inget fel får dölja rapporten.
        let mut avbruten = false;
        let mut klara = 0;
        let mut rclonefel: Vec<String> = Vec::new();
        let svarar = || plan.mappar.svarar();
        for till in [Till::Malet, Till::Kallan] {
            let mut filer = plan.namn(till, |_| true);
            filer.retain(|fil| !hoppa.contains(fil));
            if filer.is_empty() || avbruten {
                continue;
            }
            let fore = klara;
            let nummer: HashMap<_, _> = (plan.poster.iter().enumerate())
                .filter(|(_, post)| post.till == till)
                .map(|(nr, post)| (post.sokvag.replace('\\', "/"), nr))
                .collect();
            let folj = |besked: Besked| {
                fortsatt(match besked {
                    Besked::Lage { byte, fil } => Framsteg::Kopierar {
                        byte: fore + byte,
                        fil: fil.and_then(|(namn, del)| Some((*nummer.get(namn)?, del))),
                    },
                    Besked::Kopierad(namn) => match nummer.get(namn) {
                        Some(nr) => Framsteg::Kopierad(*nr),
                        None => return true,
                    },
                    Besked::Fel(fel) => Framsteg::Fel(fel.to_owned()),
                })
            };
            match rclone.kor(&plan.jobb(till, &nu.tid, &filer, &svarar), false, &folj) {
                Ok(svar) => {
                    avbruten |= svar.avbruten;
                    rclonefel.extend(svar.fel);
                }
                Err(orsak) => fel.push(orsak),
            }
            klara += plan.poster_till(till).map(|p| p.fil.storlek).sum::<u64>();
        }
        fel.extend(plan.stada(&nu.tid, &fanns));
        // Svarar mapparna är det användaren som har avbrutit, och då läses inget
        // mer. Annars kontrolleras det som går.
        let stoppad = Cell::new(avbruten && plan.mappar.svarar());
        let mut verifierade = 0;
        // Filer som inte blev rätt, och hur det gick första gången.
        let mut omgora: Vec<(usize, Utfall)> = Vec::new();
        for (nr, post) in plan.poster.iter().enumerate() {
            if avbruten && plan.orord(post, &nu.tid) {
                verifierade += post.fil.storlek;
                continue;
            }
            let last = Cell::new(0);
            let avbrots = Cell::new(false);
            let folj = |antal| {
                last.set(last.get() + antal);
                // Både originalet och kopian läses.
                let del = (last.get() / 2).min(post.fil.storlek);
                let mer = fortsatt(Framsteg::Verifierar {
                    byte: verifierade + del,
                    fil: (nr, del),
                });
                avbrots.set(avbrots.get() || !mer);
                mer
            };
            if !stoppad.get() && !folj(0) {
                stoppad.set(true);
                avbruten = true;
                if plan.orord(post, &nu.tid) {
                    continue;
                }
            }
            let mut utfall = if post.mapp {
                Some(plan.skapa_mapp(post))
            } else if stoppad.get() {
                plan.overifierad(post, &nu.tid)
            } else {
                Some(plan.granska(post, &nu.tid, &folj))
            };
            verifierade += post.fil.storlek;
            if avbrots.get() && !stoppad.get() {
                stoppad.set(true);
                // Hann filen läsas klart är den verifierad ändå.
                if utfall.as_ref().is_some_and(|u| u.fel.is_some()) {
                    utfall = plan.overifierad(post, &nu.tid);
                    avbruten = true;
                }
                avbruten |= nr + 1 < plan.poster.len();
            }
            let Some(mut utfall) = utfall else {
                continue;
            };
            if !post.mapp && !utfall.overifierad && utfall.fel.is_some() && !stoppad.get() {
                if plan.orord(post, &nu.tid) {
                    utfall.fel = Some(inte_kopierad(&post.sokvag, &rclonefel));
                }
                omgora.push((nr, utfall));
                continue;
            }
            if !utfall.overifierad {
                fortsatt(Framsteg::Verifierad(nr, utfall.fel.clone()));
            }
            let _ = nu.logg.skriv(vec![Rad::Utfall { nr, utfall }]);
        }
        // Det som inte blev rätt kopieras en gång till och verifieras igen.
        let mut omgjorda = BTreeSet::new();
        if !omgora.is_empty() && !avbruten && plan.mappar.svarar() {
            let nummer: Vec<usize> = omgora.iter().map(|(nr, _)| *nr).collect();
            let vidare = |_: Besked| {
                fortsatt(Framsteg::Verifierar {
                    byte: verifierade,
                    fil: (nummer[0], 0),
                })
            };
            let (gjorda, meddelanden) = plan.kopiera_om(&nu.tid, rclone, &nummer, &svarar, &vidare);
            omgjorda = gjorda;
            fel.extend(meddelanden);
        }
        let mut alla_ratt = true;
        for (nr, forsta) in omgora {
            let post = &plan.poster[nr];
            let utfall = if omgjorda.contains(&nr) && !avbruten {
                let avbrots = Cell::new(false);
                let folj = |antal: u64| {
                    let mer = fortsatt(Framsteg::Verifierar {
                        byte: verifierade,
                        fil: (nr, antal.min(post.fil.storlek)),
                    });
                    avbrots.set(avbrots.get() || !mer);
                    mer
                };
                let mut ny = plan.granska(post, &nu.tid, &folj);
                if avbrots.get() {
                    avbruten = true;
                    ny = plan.overifierad(post, &nu.tid).unwrap_or(forsta);
                } else if ny.fel.is_some() && plan.orord(post, &nu.tid) {
                    ny.fel = Some(inte_kopierad(&post.sokvag, &rclonefel));
                }
                if ny.fel.is_none() {
                    fel.push(Text::av(|s| {
                        skriv!(
                            s,
                            "{}: blev inte rätt första gången, så filen kopierades och verifierades en gång till. Nu stämmer den.",
                            "{}: was not right the first time, so the file was copied and verified once more. Now it matches.",
                            post.sokvag
                        )
                    }));
                }
                ny
            } else {
                forsta
            };
            alla_ratt &= utfall.fel.is_none();
            if !utfall.overifierad {
                fortsatt(Framsteg::Verifierad(nr, utfall.fel.clone()));
            }
            let _ = nu.logg.skriv(vec![Rad::Utfall { nr, utfall }]);
        }
        // Rclones fel från första försöket behövs inte om allt blev rätt.
        let rensa = alla_ratt && !omgjorda.is_empty();
        let rclonefel = rclonefel.into_iter().filter(|text| {
            !rensa
                || !(text.starts_with("Attempt ")
                    || omgjorda.iter().any(|nr| {
                        text.starts_with(&format!(
                            "{}:",
                            plan.poster[*nr].sokvag.replace('\\', "/")
                        ))
                    }))
        });
        let mut alla_fel: Vec<Text> = rclonefel.map(|text| Text::lika(&text)).collect();
        alla_fel.extend(fel);
        let mut fel = alla_fel;
        if avbruten && !plan.mappar.svarar() {
            fel.insert(
                0,
                Text::ny(
                    "En av mapparna slutade svara, så kopieringen stoppades. Originalen är orörda",
                    "One of the folders stopped responding, so the copying was stopped. The originals are untouched",
                ),
            );
        }
        Ok(nu.slut(avbruten, fel))
    }
}

impl Forberedd {
    /// Mapparna som saknas på sidan dit filerna ska.
    fn nya_mappar(&self) -> Result<Vec<(Till, String)>, Text> {
        let mut nya = Vec::new();
        for till in [Till::Malet, Till::Kallan] {
            let (_, mal) = self.sidor(till);
            let mappar = self.poster_till(till).filter_map(|post| {
                let plats = Path::new(&post.sokvag);
                if post.mapp {
                    Some(plats)
                } else {
                    plats.parent()
                }
            });
            nya.extend((nya_mappar(mal, mappar)?.into_iter()).map(|mapp| (till, mapp)));
        }
        Ok(nya)
    }

    /// Om det ser ut som före kopieringen, så att det aldrig blev filens tur.
    /// Är något oklart kontrolleras filen som vanligt.
    fn orord(&self, post: &Planpost, tid: &str) -> bool {
        let gammal =
            (self.mappar.korg(post.till).korgens_sokvag()).join(i_korgen(tid, &post.sokvag));
        let (_, mal) = self.sidor(post.till);
        let nu = mal.uppgift(Path::new(&post.sokvag));
        !gammal.exists()
            && match (&post.ersatter, nu) {
                (None, Ok(None)) => true,
                (Some(ersatt), Ok(Some(typ))) => ar(&typ, ersatt),
                _ => false,
            }
    }

    /// Skapar en mapp som inte har några filer. De andra skapar rclone.
    fn skapa_mapp(&self, post: &Planpost) -> Utfall {
        let (_, mal) = self.sidor(post.till);
        Utfall {
            fel: flytta::mappar(mal, Path::new(&post.sokvag)).err(),
            undanlagd: None,
            summa: None,
            overifierad: false,
        }
    }

    /// En fil som är kopierad men inte läst, eftersom användaren avbröt.
    /// `None` om det inte hann bli någon kopia.
    fn overifierad(&self, post: &Planpost, tid: &str) -> Option<Utfall> {
        let (_, mal) = self.sidor(post.till);
        let nu = mal.uppgift(Path::new(&post.sokvag));
        let framme =
            matches!(nu, Ok(Some(Typ::Fil { storlek, .. })) if storlek == post.fil.storlek);
        let gammal =
            (self.mappar.korg(post.till).korgens_sokvag()).join(i_korgen(tid, &post.sokvag));
        if !framme && !gammal.is_file() {
            return None;
        }
        Some(Utfall {
            fel: Some(if framme {
                Text::ny(
                    "Kopierad men inte verifierad. Filen jämförs på innehållet nästa gång",
                    "Copied but not verified. The content of the file is compared next time",
                )
            } else {
                Text::ny("Kopian blev inte klar", "The copy was not finished")
            }),
            undanlagd: gammal.is_file().then(|| gammal.display().to_string()),
            summa: None,
            overifierad: framme,
        })
    }

    /// Städar efter ett avbrott mitt i en fil, så att det ser ut som före den.
    /// En halvfärdig kopia från den här kopieringen raderas, eftersom filen
    /// kopieras om från början. En äldre halvfärdig kopia läggs i
    /// papperskorgen. En fil som skulle ersättas läggs tillbaka. Ger det som
    /// inte gick.
    fn stada(&self, tid: &str, fanns: &BTreeSet<(Till, PathBuf)>) -> Vec<Text> {
        let mut kvar = Vec::new();
        for till in [Till::Malet, Till::Kallan] {
            for halv in self.halva(till) {
                let (_, sida) = self.sidor(till);
                let ny = i_korgen(tid, &halv.to_string_lossy());
                let svar = match fanns.contains(&(till, halv.clone())) {
                    true => self.mappar.korg(till).ta_emot(sida, &halv, &ny),
                    false => Korgplats::radera_halv(sida, &halv),
                };
                if svar.is_err() {
                    let plats = sida.vanlig_sokvag(&halv);
                    kvar.push(Text::av(|s| {
                        skriv!(
                            s,
                            "En halvfärdig kopia ligger kvar: {}",
                            "An unfinished copy remains: {}",
                            plats.display()
                        )
                    }));
                }
            }
        }
        for post in self.poster.iter().filter(|post| post.ersatter.is_some()) {
            let (_, mal) = self.sidor(post.till);
            let plats = Path::new(&post.sokvag);
            if mal.uppgift(plats) != Ok(None) {
                continue;
            }
            // Går det inte ligger den kvar i papperskorgen, och det syns i
            // rapporten.
            let korg = self.mappar.korg(post.till);
            let _ = korg.ge_tillbaka(&i_korgen(tid, &post.sokvag), mal, plats);
        }
        kvar
    }

    /// Kopierar filerna i `nummer` en gång till. En kopia som finns men inte
    /// stämmer läggs först i papperskorgen, i en egen mapp med en senare tid,
    /// eftersom en ersatt fil kan ligga på dess plats under `tid`. Svarar med
    /// filerna som kopierades igen, och det som inte gick.
    fn kopiera_om(
        &self,
        tid: &str,
        rclone: &Rclone,
        nummer: &[usize],
        svarar: &dyn Fn() -> bool,
        folj: &dyn Fn(Besked) -> bool,
    ) -> (BTreeSet<usize>, Vec<Text>) {
        let mut fel = Vec::new();
        let mut gora = BTreeSet::new();
        let mut felaktiga = Vec::new();
        for &nr in nummer {
            let post = &self.poster[nr];
            if self.orord(post, tid) {
                gora.insert(nr);
            } else {
                let (_, mal) = self.sidor(post.till);
                match mal.uppgift(Path::new(&post.sokvag)) {
                    Ok(Some(Typ::Fil { .. })) => felaktiga.push(nr),
                    // Platsen är tom, så filen kan kopieras dit direkt.
                    Ok(None) => {
                        gora.insert(nr);
                    }
                    _ => {}
                }
            }
        }
        if !felaktiga.is_empty() {
            match self.lagg_undan(tid, &felaktiga) {
                Ok(()) => gora.extend(felaktiga),
                Err(orsak) => fel.push(orsak),
            }
        }
        for till in [Till::Malet, Till::Kallan] {
            let filer: BTreeSet<String> = (gora.iter())
                .map(|nr| &self.poster[*nr])
                .filter(|post| post.till == till)
                .map(|post| post.sokvag.replace('\\', "/"))
                .collect();
            if filer.is_empty() {
                continue;
            }
            match rclone.kor(&self.jobb(till, tid, &filer, svarar), false, folj) {
                Ok(svar) => fel.extend(svar.fel.iter().map(|fel| Text::lika(fel))),
                Err(orsak) => fel.push(orsak),
            }
        }
        (gora, fel)
    }

    /// Lägger kopior som inte stämde i papperskorgen, under en ny tid, och
    /// skriver varifrån de kom. Går något inte görs inget mer med dem.
    fn lagg_undan(&self, tid: &str, nummer: &[usize]) -> Result<(), Text> {
        // En ny sekund, och en mapp som inte finns i någon av papperskorgarna.
        let mut ny = klockan();
        for _ in 0..40 {
            let ledig = (self.mappar.korgar.iter()).all(|plats| {
                plats.finns().is_ok_and(|korg| {
                    korg.is_none_or(|korg| {
                        korg.uppgift(Path::new(&ny)).is_ok_and(|typ| typ.is_none())
                    })
                })
            });
            if ny.as_str() != tid && ledig {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(100));
            ny = klockan();
        }
        let mut historik: Vec<(Diskkalla, PathBuf, Vec<Ursprung>)> = Vec::new();
        for &nr in nummer {
            let post = &self.poster[nr];
            let plats = self.mappar.korg(post.till);
            let rad = Ursprung {
                rot: rot(self.mappar.sida(post.till)),
                sokvag: post.sokvag.clone(),
                orsak: Orsak::Felaktig,
            };
            // Ligger mapparna bredvid varandra har de samma papperskorg.
            match historik
                .iter_mut()
                .find(|(_, sokvag, _)| *sokvag == plats.korgens_sokvag())
            {
                Some((_, _, rader)) => rader.push(rad),
                None => historik.push((plats.skapa()?, plats.korgens_sokvag(), vec![rad])),
            }
        }
        for (korg, _, rader) in &historik {
            flytta::mappar(korg, Path::new(HISTORIK))?;
            skriv_historik(korg, &ny, rader).map_err(|e| {
                Text::av(|s| {
                    skriv!(
                        s,
                        "Papperskorgens historik kunde inte skrivas: {e}",
                        "The history of the recycle bin could not be written: {e}"
                    )
                })
            })?;
        }
        for &nr in nummer {
            let post = &self.poster[nr];
            let (_, mal) = self.sidor(post.till);
            let plats = Path::new(&post.sokvag);
            self.mappar
                .korg(post.till)
                .ta_emot(mal, plats, &i_korgen(&ny, &post.sokvag))?;
        }
        Ok(())
    }

    /// Tittar på disken i stället för att lita på vad rclone sade.
    fn granska(&self, post: &Planpost, tid: &str, last: &dyn Fn(u64) -> bool) -> Utfall {
        let gammal = self
            .mappar
            .korg(post.till)
            .korgens_sokvag()
            .join(i_korgen(tid, &post.sokvag));
        let undanlagd = gammal.is_file().then_some(gammal);
        let (mut summa, mut fel) = match self.lika(post, last) {
            Ok(summa) => (Some(summatext(&summa)), None),
            Err(fel) => (None, Some(fel)),
        };
        // Avbröts kopieringen mitt i en fil som ersätts är platsen tom.
        let (_, mal) = self.sidor(post.till);
        if undanlagd.is_some() && mal.uppgift(Path::new(&post.sokvag)) == Ok(None) {
            fel = Some(Text::ny(
                "Kopian blev inte klar. Den gamla filen ligger i papperskorgen och kan återställas",
                "The copy was not finished. The old file is in the recycle bin and can be restored",
            ));
        }
        // Den gamla filen måste finnas kvar någonstans.
        if let (None, Some(ersatt)) = (&fel, &post.ersatter) {
            let kvar = undanlagd
                .as_ref()
                .and_then(|fil| fil.metadata().ok())
                .is_some_and(|m| m.len() == ersatt.storlek);
            if !kvar {
                summa = None;
                fel = Some(Text::ny(
                    "Den ersatta filen hittas inte i papperskorgen",
                    "The replaced file is not in the recycle bin",
                ));
            }
        }
        Utfall {
            fel,
            undanlagd: undanlagd.map(|fil| fil.display().to_string()),
            summa,
            overifierad: false,
        }
    }

    fn lika(&self, post: &Planpost, last: &dyn Fn(u64) -> bool) -> Result<Summa, Text> {
        let sokvag = Path::new(&post.sokvag);
        let (fran, till) = self.sidor(post.till);
        match till.uppgift(sokvag).map_err(|e| e.0)? {
            Some(Typ::Fil { .. }) => {}
            _ => return Err(Text::ny("Kopian finns inte", "The copy does not exist")),
        }
        let [original, kopia] = summor([(fran, sokvag), (till, sokvag)], last);
        let summa = original?;
        if summa == kopia? {
            Ok(summa)
        } else {
            Err(Text::ny(
                "Innehållet är inte detsamma som i originalet",
                "The content is not the same as in the original",
            ))
        }
    }

    /// Halvfärdiga kopior av filerna i planen, som blev kvar efter ett avbrott.
    fn halva(&self, till: Till) -> Vec<PathBuf> {
        let (_, sida) = self.sidor(till);
        let mut mappar: BTreeMap<&Path, Vec<&str>> = BTreeMap::new();
        for post in self.poster_till(till).filter(|post| !post.mapp) {
            let plats = Path::new(&post.sokvag);
            if let (Some(mapp), Some(namn)) = (plats.parent(), plats.file_name()) {
                let namn = namn.to_str().unwrap_or_default();
                mappar.entry(mapp).or_default().push(namn);
            }
        }
        let mut halva = Vec::new();
        for (mapp, namn) in mappar {
            for post in sida.lista(mapp).unwrap_or_default() {
                // Rclone kortar långa namn.
                let hor_hit = (post.namn.to_str())
                    .and_then(halvfardig)
                    .is_some_and(|fil| namn.iter().any(|namn| namn.starts_with(fil)));
                if hor_hit {
                    halva.push(mapp.join(&post.namn));
                }
            }
        }
        halva
    }
}

/// Läser två filer som ska vara lika och ger var sin kontrollsumma. Ligger
/// filerna på olika diskar läses de samtidigt. `last` får veta hur mycket som
/// är läst, och svarar nej för att avbryta.
pub(crate) fn summor(
    filer: [(&Diskkalla, &Path); 2],
    last: &dyn Fn(u64) -> bool,
) -> [Result<Summa, Text>; 2] {
    let [a, b] = filer;
    if a.0.volym() == b.0.volym() {
        // En mekanisk disk blir långsammare av två filer på en gång.
        return [a, b].map(|(sida, sokvag)| en_summa(sida, sokvag, last));
    }
    let stopp = AtomicBool::new(false);
    thread::scope(|tradar| {
        let (skicka, svar) = mpsc::channel();
        let las = filer.map(|(sida, sokvag)| {
            let (skicka, stopp) = (skicka.clone(), &stopp);
            tradar.spawn(move || {
                let last = |antal| {
                    let _ = skicka.send(antal);
                };
                summa(sida, sokvag, &last, &|| !stopp.load(Relaxed))
            })
        });
        drop(skicka);
        for antal in svar {
            if !last(antal) {
                stopp.store(true, Relaxed);
            }
        }
        las.map(|trad| trad.join().expect("läsningen kraschade"))
    })
}

/// Som `summor`, för en fil i taget.
fn en_summa(sida: &Diskkalla, sokvag: &Path, last: &dyn Fn(u64) -> bool) -> Result<Summa, Text> {
    let stopp = Cell::new(false);
    let last = |antal| stopp.set(stopp.get() || !last(antal));
    summa(sida, sokvag, &last, &|| !stopp.get())
}

fn summa(
    sida: &Diskkalla,
    sokvag: &Path,
    last: &dyn Fn(u64),
    fortsatt: &dyn Fn() -> bool,
) -> Result<Summa, Text> {
    let fil = sida.oppna(sokvag).map_err(|e| e.0)?;
    filsumma(Foljd { fil, last }, fortsatt).map_err(|e| match e {
        Innehallsfel::Las(fel) => fel.0,
        Innehallsfel::Avbruten => Text::ny("Avbruten", "Cancelled"),
    })
}

pub(crate) fn summatext(summa: &Summa) -> String {
    summa.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Filen blev aldrig kopierad. Det rclone sade om den står med, om det finns.
fn inte_kopierad(sokvag: &str, rclonefel: &[String]) -> Text {
    let namn = format!("{}:", sokvag.replace('\\', "/"));
    let orsak = (rclonefel.iter())
        .find_map(|fel| fel.strip_prefix(&namn))
        .map(str::trim);
    match orsak {
        Some(orsak) => Text::av(|s| {
            skriv!(
                s,
                "Filen kopierades inte, och originalet är orört. Orsak: {orsak}",
                "The file was not copied, and the original is untouched. Reason: {orsak}"
            )
        }),
        None => Text::ny(
            "Filen kopierades inte, och originalet är orört",
            "The file was not copied, and the original is untouched",
        ),
    }
}
