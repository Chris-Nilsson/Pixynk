//! Papperskorgen: filer som användaren väljer, och filer som ersätts eller
//! ångras, ligger kvar här tills användaren återställer eller raderar dem.
//!
//! En fil ligger som `Pixynk papperskorg\<tid>\<platsen den hade>`. Det som
//! visas är alltid det som finns på disken. Historiken säger bara varifrån
//! filerna kom, så mappen går också att ändra i Utforskaren.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use karna::filter::{alltid_dold, ny_papperskorg, KORGNAMN, UNDANLAGT};
use karna::kalla::{namnnyckel, Diskkalla, Kalla, Lasfel, Overlapp, Tid, Typ};
use karna::plan::{halvfardig, Filuppgift, Plan, Till};
use karna::skriv;
use karna::text::Text;
use karna::volym::tider;
use serde::Serialize;

use crate::disk::pa_natverket;
use crate::kontroll::{ar, hela, oppna_plan, Granser, Hinder, Mappar, Villkor};
use crate::kopiering::Framsteg;
use crate::korgfiler::{ar_egen, las_historik, mark, Orsak, Ursprung};
use crate::rapport::{las_utan_angrade, Rad, Rapport, Slag, Utfall};
use crate::tillfalle::{ar_tid, rot, sida, tidstext, Tillfalle};
use crate::{angra, flytta, radera};

/// Var en fil hamnar, räknat från papperskorgen.
pub(crate) fn i_korgen(tid: &str, sokvag: &str) -> PathBuf {
    Path::new(tid).join(sokvag)
}

/// Mappen som papperskorgen för en sida ligger i, eller ska skapas i, och
/// papperskorgens namn.
#[derive(Clone, Debug)]
pub(crate) struct Korgplats(Diskkalla, &'static str);

impl Korgplats {
    /// Utan ett eget val ligger papperskorgen bredvid den jämförda mappen.
    /// Högst upp på en disk eller delning finns inget bredvid, och då ligger
    /// den inuti, där jämförelsen alltid döljer den.
    pub fn for_sidan(
        granser: &Granser,
        sida: &Diskkalla,
        vald: Option<&Path>,
    ) -> Result<Self, Text> {
        let rot = sida.vanlig_sokvag(Path::new(""));
        let mapp = match vald {
            Some(vald) => Diskkalla::ny(vald).map_err(|fel| {
                Text::av(|s| {
                    skriv!(
                        s,
                        "Mappen för papperskorgen, {}, kan inte öppnas: {}",
                        "The folder for the recycle bin, {}, cannot be opened: {}",
                        vald.display(),
                        fel.0.pa(s)
                    )
                })
            })?,
            None => (rot.parent())
                .and_then(|bredvid| Diskkalla::ny(bredvid).ok())
                .filter(|bredvid| bredvid.volym() == sida.volym())
                .unwrap_or_else(|| sida.clone()),
        };
        let plats = mapp.vanlig_sokvag(Path::new(""));
        if plats.iter().any(|del| alltid_dold(&namnnyckel(del))) {
            return Err(Text::ny(
                "Papperskorgen kan inte ligga i en annan papperskorg",
                "The recycle bin cannot be inside another recycle bin",
            ));
        }
        if mapp.volym() != sida.volym() || pa_natverket(&plats)? != pa_natverket(&rot)? {
            return Err(Text::ny(
                "Papperskorgen måste ligga på samma disk som filerna",
                "The recycle bin must be on the same drive as the files",
            ));
        }
        granser.far_ha_korg(&mapp)?;
        // En papperskorg som redan finns används, även med ett äldre namn.
        let namn = (KORGNAMN.into_iter())
            .find(|namn| matches!(mapp.uppgift(Path::new(namn)), Ok(Some(Typ::Mapp))))
            .unwrap_or_else(ny_papperskorg);
        Ok(Self(mapp, namn))
    }

    pub fn korgens_sokvag(&self) -> PathBuf {
        self.0.vanlig_sokvag(Path::new(self.1))
    }

    pub fn finns(&self) -> Result<Option<Diskkalla>, Text> {
        self.mapp(self.1)
    }

    fn mapp(&self, namn: &str) -> Result<Option<Diskkalla>, Text> {
        match self.0.uppgift(Path::new(namn)).map_err(|e| e.0)? {
            None => Ok(None),
            Some(Typ::Mapp) => Diskkalla::ny(&self.0.plats(Path::new(namn)))
                .map(Some)
                .map_err(|e| e.0),
            Some(_) => Err(Text::av(|s| {
                skriv!(
                    s,
                    "{} är inte en vanlig mapp",
                    "{} is not an ordinary folder",
                    self.0.vanlig_sokvag(Path::new(namn)).display()
                )
            })),
        }
    }

    pub fn skapa(&self) -> Result<Diskkalla, Text> {
        self.0.kontrollera_rot().map_err(|e| e.0)?;
        let ny = flytta::mappar(&self.0, Path::new(self.1))?;
        let korg = self.finns()?.ok_or_else(borta)?;
        if ny {
            mark(&korg);
        }
        Ok(korg)
    }

    /// Lägger en fil i papperskorgen. Skriver aldrig över något.
    pub fn ta_emot(&self, sida: &Diskkalla, fil: &Path, ny: &Path) -> Result<(), Text> {
        flytta::fil(sida, fil, &self.skapa()?, ny)
    }

    /// Raderar en halvfärdig kopia från den här kopieringen. Den behövs inte,
    /// eftersom filen kopieras om från början.
    pub fn radera_halv(sida: &Diskkalla, fil: &Path) -> Result<(), Text> {
        radera::halv_kopia(sida, fil)
    }

    /// Lägger tillbaka en fil, om den finns här. Skriver aldrig över något.
    pub fn ge_tillbaka(&self, fil: &Path, sida: &Diskkalla, plats: &Path) -> Result<(), Text> {
        match self.finns()? {
            Some(korg) => flytta::fil(&korg, fil, sida, plats),
            None => Ok(()),
        }
    }
}

fn borta() -> Text {
    Text::ny("Filen finns inte längre", "The file no longer exists")
}

fn andrad() -> Text {
    Text::ny(
        "Filen har ändrats sedan den visades",
        "The file has changed since it was shown",
    )
}

/// Kontrollerar platserna som användaren har valt för papperskorgarna, och ger
/// hela sökvägen till dem.
pub fn granska_korgar(
    [kalla, mal]: [&Path; 2],
    granser: &Granser,
    villkor: &Villkor,
) -> Result<[String; 2], Vec<Hinder>> {
    Ok(Mappar::oppna([kalla, mal], granser, villkor)?.korgsokvagar())
}

impl Mappar {
    fn korgsokvagar(&self) -> [String; 2] {
        (self.korgar.each_ref()).map(|plats| plats.korgens_sokvag().display().to_string())
    }
}

/// Flyttar filer till papperskorgen. `till` är här sidan som filen ligger på.
/// En fil som inte går att flytta stoppar inte de andra. Är orsaken att filen är
/// raderad på den andra sidan får den inte ha kommit tillbaka dit.
pub fn flytta_hit(
    plan: Plan,
    orsak: Orsak,
    granser: &Granser,
    villkor: &Villkor,
    loggmapp: &Path,
    fortsatt: &dyn Fn(Framsteg) -> bool,
) -> Result<Rapport, Vec<Hinder>> {
    let pa_sidan = |till| plan.poster.iter().any(|post| post.till == till);
    let mappar = oppna_plan(
        [&plan.kalla, &plan.mal],
        plan.poster.is_empty(),
        granser,
        villkor,
        pa_sidan,
    )?;
    let filer = plan.poster.iter().map(|post| Rad::Fil {
        sokvag: post.sokvag.clone(),
        till: post.till,
        storlek: post.fil.storlek,
        ersatter: false,
        fran: None,
        mapp: false,
    });
    let filer = filer.collect();
    let mut nu = Tillfalle::borja(loggmapp, &mappar, Slag::Papperskorg, None, filer)?;
    let valda: Vec<_> = (plan.poster.iter())
        .map(|post| (post.till, &*post.sokvag, orsak))
        .collect();
    let korgar = nu.korgar(&mappar, &valda)?;
    let tid = nu.tid.clone();
    Ok(nu.kor(&mappar, plan.poster.len(), fortsatt, |nr| {
        let post = &plan.poster[nr];
        let svar = korgar[sida(post.till)]
            .as_ref()
            .ok_or_else(borta)
            .and_then(|korg| {
                let andra = mappar.sida(post.till.andra());
                if orsak == Orsak::Raderad {
                    let dar = andra.uppgift(Path::new(&post.sokvag)).map_err(|e| e.0)?;
                    andra.kontrollera_rot().map_err(|e| e.0)?;
                    if dar.is_some() {
                        return Err(andrad());
                    }
                }
                let ny = i_korgen(&tid, &post.sokvag);
                flytta_en(mappar.sida(post.till), &post.sokvag, &post.fil, korg, &ny)?;
                Ok(korg.vanlig_sokvag(&ny).display().to_string())
            });
        Some(utfall(svar.map(Some)))
    }))
}

fn flytta_en(
    fran: &Diskkalla,
    sokvag: &str,
    vantad: &Filuppgift,
    korg: &Diskkalla,
    ny: &Path,
) -> Result<(), Text> {
    let sokvag = Path::new(sokvag);
    if sokvag.iter().any(|del| alltid_dold(&namnnyckel(del))) {
        return Err(Text::ny(
            "Filen ligger redan i en papperskorg",
            "The file is already in a recycle bin",
        ));
    }
    match fran.uppgift(sokvag).map_err(|e| e.0)? {
        None => return Err(borta()),
        Some(Typ::Fil {
            bara_i_molnet: true,
            ..
        }) => {
            return Err(Text::ny(
                "Filen finns bara i molnet",
                "The file is only in the cloud",
            ))
        }
        Some(typ) if ar(&typ, vantad) => {}
        Some(_) => return Err(andrad()),
    }
    flytta::fil(fran, sokvag, korg, ny)
}

fn utfall(svar: Result<Option<String>, Text>) -> Utfall {
    let (fel, undanlagd) = match svar {
        Ok(undanlagd) => (None, undanlagd),
        Err(fel) => (Some(fel), None),
    };
    Utfall {
        fel,
        undanlagd,
        summa: None,
        overifierad: false,
    }
}

/// Papperskorgarna för två mappar, som de såg ut när de lästes.
#[derive(Debug, Serialize)]
pub struct Papperskorg {
    pub poster: Vec<Korgpost>,
    /// Antalet filer som kommer från andra mappar. De visas inte.
    pub andra: usize,
    /// Antalet dolda Mac-filer som en NAS har flyttat ihop med sina filer.
    /// De följer med när filen återställs eller raderas.
    pub medfoljande: usize,
    pub meddelanden: Vec<Text>,
    /// Var nya filer hamnar, för källan och för målet.
    pub platser: [String; 2],
    #[serde(skip)]
    mappar: Mappar,
    #[serde(skip)]
    korgar: Vec<Diskkalla>,
}

#[derive(Debug, Serialize)]
pub struct Korgpost {
    /// Sidan som filen hör till.
    pub till: Till,
    /// Platsen som filen hade, räknat från den jämförda mappen.
    pub sokvag: String,
    pub orsak: Orsak,
    /// När filen hamnade här, i samma form som rapporternas tid.
    pub flyttad: Option<String>,
    pub skapad: Option<String>,
    pub storlek: u64,
    /// Om filen ersattes och den nya versionen ligger på platsen. Då kan de
    /// byta plats.
    pub kan_bytas: bool,
    #[serde(skip)]
    korg: usize,
    #[serde(skip)]
    plats: PathBuf,
    #[serde(skip)]
    andrad: u64,
}

/// En mapp med filer som ska visas.
struct Korg {
    mapp: Diskkalla,
    /// Sidorna som använder den.
    sidor: Vec<Till>,
    /// Om det är mappen som användes före version 0.11.0. Rapporterna säger
    /// då varifrån filerna kom.
    aldre: bool,
}

impl Papperskorg {
    /// Läser vad som finns. `tidigare` är mappar där användaren har haft
    /// papperskorgen förut.
    pub fn las(
        [kalla, mal]: [&Path; 2],
        granser: &Granser,
        villkor: &Villkor,
        tidigare: &[Vec<PathBuf>; 2],
        loggmapp: &Path,
    ) -> Result<Self, Vec<Hinder>> {
        let mappar = Mappar::oppna([kalla, mal], granser, villkor)?;
        let mut meddelanden = Vec::new();
        let mut korgar: Vec<Korg> = Vec::new();
        for till in [Till::Kallan, Till::Malet] {
            let sidan = mappar.sida(till);
            let gamla = std::iter::once(None)
                .chain(tidigare[sida(till)].iter().map(Some))
                .filter_map(|vald| {
                    Korgplats::for_sidan(granser, sidan, vald.map(|vald| &**vald))
                        .map_err(|fel| meddelanden.push(fel))
                        .ok()
                });
            let platser: Vec<_> = gamla.chain([mappar.korg(till).clone()]).collect();
            for plats in platser {
                let namn = KORGNAMN.map(|namn| (namn, false));
                for (namn, aldre) in namn.into_iter().chain([(UNDANLAGT, true)]) {
                    match plats.mapp(namn) {
                        Ok(Some(mapp)) => lagg_till(&mut korgar, mapp, till, aldre),
                        Ok(None) => {}
                        Err(fel) => meddelanden.push(fel),
                    }
                }
            }
        }
        let mut svar = Self {
            poster: Vec::new(),
            andra: 0,
            medfoljande: 0,
            meddelanden,
            platser: mappar.korgsokvagar(),
            korgar: korgar.iter().map(|korg| korg.mapp.clone()).collect(),
            mappar,
        };
        for (nr, korg) in korgar.iter().enumerate() {
            svar.las_korg(nr, korg, loggmapp);
        }
        Ok(svar)
    }

    fn las_korg(&mut self, nr: usize, korg: &Korg, loggmapp: &Path) {
        let mut historik: HashMap<String, HashMap<String, Ursprung>> = HashMap::new();
        let filer = self.filer(&korg.mapp);
        let platser: HashSet<PathBuf> = filer.iter().map(|fil| fil.plats.clone()).collect();
        for fil in filer {
            // Mappen med tiden först, om filen ligger i en sådan.
            let mut delar = fil.plats.components();
            let tid = (delar.next())
                .map(|del| del.as_os_str().to_string_lossy().into_owned())
                .filter(|namn| ar_tid(namn));
            let inuti = match tid {
                Some(_) => delar.as_path(),
                None => &fil.plats,
            };
            let sokvag = inuti.to_string_lossy().into_owned();
            let ursprung = tid.as_ref().and_then(|tid| {
                historik
                    .entry(tid.clone())
                    .or_insert_with(|| match korg.aldre {
                        true => ur_rapporten(loggmapp, tid, &korg.mapp),
                        false => las_historik(&korg.mapp, tid),
                    })
                    .get(&sokvag)
            });
            let (till, orsak) = match ursprung {
                None if hor_ihop(&fil.plats).is_some_and(|fil| platser.contains(&fil)) => {
                    self.medfoljande += 1;
                    continue;
                }
                None if (fil.plats.file_name())
                    .is_some_and(|namn| namn.to_str().and_then(halvfardig).is_some()) =>
                {
                    (korg.sidor[0], Orsak::Halv)
                }
                None => (korg.sidor[0], Orsak::Okand),
                Some(ursprung) => {
                    let hor_hit = |till: &&Till| {
                        namnnyckel(rot(self.mappar.sida(**till)).as_ref())
                            == namnnyckel(ursprung.rot.as_ref())
                    };
                    let Some(till) = korg.sidor.iter().find(hor_hit) else {
                        self.andra += 1;
                        continue;
                    };
                    (*till, ursprung.orsak)
                }
            };
            let kan_bytas = matches!(orsak, Orsak::Ersatt | Orsak::Bytt)
                && (self.mappar.sida(till).uppgift(Path::new(&sokvag)))
                    .is_ok_and(|typ| matches!(typ, Some(Typ::Fil { .. })));
            self.poster.push(Korgpost {
                kan_bytas,
                till,
                sokvag,
                orsak,
                flyttad: tid,
                skapad: tidstext(Tid(fil.skapad)),
                storlek: fil.storlek,
                korg: nr,
                plats: fil.plats,
                andrad: fil.andrad,
            });
        }
    }

    /// Alla filer i en papperskorg. Länkar följs aldrig.
    fn filer(&mut self, korg: &Diskkalla) -> Vec<Fil> {
        let mut filer = Vec::new();
        let mut kvar = vec![PathBuf::new()];
        while let Some(mapp) = kvar.pop() {
            let poster = fs::read_dir(korg.plats(&mapp)).and_then(|poster| {
                let uppgifter = poster.map(|post| {
                    let post = post?;
                    Ok((karna::filnamn(post.file_name()), post.metadata()?))
                });
                uppgifter.collect::<std::io::Result<Vec<_>>>()
            });
            let poster = match poster {
                Ok(poster) => poster,
                Err(fel) => {
                    let Lasfel(fel) = fel.into();
                    self.meddelanden.push(Text::av(|s| {
                        skriv!(
                            s,
                            "{} kunde inte läsas: {}",
                            "{} could not be read: {}",
                            korg.vanlig_sokvag(&mapp).display(),
                            fel.pa(s)
                        )
                    }));
                    continue;
                }
            };
            for (namn, info) in poster {
                let plats = mapp.join(namn);
                if info.file_type().is_symlink() || ar_egen(&plats) {
                    continue;
                }
                if info.is_dir() {
                    kvar.push(plats);
                } else {
                    let [andrad, skapad] = tider(&info);
                    filer.push(Fil {
                        plats,
                        storlek: info.len(),
                        andrad: andrad.0,
                        skapad: skapad.0,
                    });
                }
            }
        }
        filer.sort_by(|a, b| a.plats.cmp(&b.plats));
        filer
    }

    /// Flyttar tillbaka filer till platserna som de hade. Finns det en annan
    /// fil där nu ligger filen kvar i papperskorgen.
    pub fn aterstall(
        &self,
        nr: &[usize],
        villkor: &Villkor,
        loggmapp: &Path,
        fortsatt: &dyn Fn(Framsteg) -> bool,
    ) -> Result<Rapport, Vec<Hinder>> {
        self.gor(
            nr,
            villkor,
            loggmapp,
            fortsatt,
            Slag::Aterstallning,
            |post| {
                if post.orsak == Orsak::Halv {
                    return Err(Text::ny(
                        "Filen är en halvfärdig kopia, så den återställs inte",
                        "The file is an unfinished copy, so it is not restored",
                    ));
                }
                if post.orsak == Orsak::Felaktig {
                    return Err(Text::ny(
                        "Filen är en kopia som inte stämde med originalet, så den återställs inte",
                        "The file is a copy that did not match the original, so it is not restored",
                    ));
                }
                if post.orsak == Orsak::Okand {
                    return Err(Text::ny(
                        "Det går inte att se var filen låg. Flytta den i Utforskaren",
                        "There is no record of where the file was. Move it in File Explorer",
                    ));
                }
                self.oforandrad(post)?;
                let korg = &self.korgar[post.korg];
                let ny = Path::new(&post.sokvag);
                let sidan = self.mappar.sida(post.till);
                if post.orsak == Orsak::Ersatt && sidan.uppgift(ny).map_err(|e| e.0)?.is_some() {
                    return Err(Text::ny(
                        "Filen ersattes vid en kopiering, och den nya versionen ligger på platsen. \
                         Välj Byt tillbaka för att byta dem",
                        "The file was replaced by a copy, and the new version is in its place. \
                         Choose Swap back to swap them",
                    ));
                }
                flytta::fil(korg, &post.plats, sidan, ny)
            },
        )
    }

    fn oforandrad(&self, post: &Korgpost) -> Result<(), Text> {
        match (self.korgar[post.korg].uppgift(&post.plats)).map_err(|e| e.0)? {
            None => Err(borta()),
            Some(typ) if ar(&typ, &post.uppgift()) => Ok(()),
            Some(_) => Err(andrad()),
        }
    }

    /// Lägger tillbaka filer som ersattes. De nya versionerna hamnar i
    /// papperskorgen, så det går att byta igen.
    pub fn byt_tillbaka(
        &self,
        nr: &[usize],
        villkor: &Villkor,
        loggmapp: &Path,
        fortsatt: &dyn Fn(Framsteg) -> bool,
    ) -> Result<Rapport, Vec<Hinder>> {
        let valda = self.valda(nr, villkor)?;
        if !valda.iter().all(|post| post.kan_bytas) {
            return Err(hela(Text::ny(
                "Bara filer som har ersatts kan bytas tillbaka",
                "Only files that have been replaced can be swapped back",
            )));
        }
        let mut nu = self.borja(&valda, loggmapp, Slag::Aterstallning, true)?;
        let nya: Vec<_> = valda
            .iter()
            .map(|post| (post.till, &*post.sokvag, Orsak::Bytt))
            .collect();
        let korgar = nu.korgar(&self.mappar, &nya)?;
        let tid = nu.tid.clone();
        Ok(nu.kor(&self.mappar, valda.len(), fortsatt, |nr| {
            let post = valda[nr];
            let korg = korgar[sida(post.till)].as_ref();
            let svar = korg.ok_or_else(borta).and_then(|korg| {
                self.oforandrad(post)?;
                let sokvag = Path::new(&post.sokvag);
                let sidan = self.mappar.sida(post.till);
                match sidan.uppgift(sokvag).map_err(|e| e.0)? {
                    Some(Typ::Fil {
                        bara_i_molnet: false,
                        ..
                    }) => {}
                    _ => return Err(Text::ny(
                        "Den nya versionen ligger inte kvar på platsen. Välj Återställ i stället",
                        "The new version is no longer in its place. Choose Restore instead",
                    )),
                }
                let ny = i_korgen(&tid, &post.sokvag);
                let aldre = (&self.korgar[post.korg], &*post.plats);
                angra::byt(sidan, sokvag, (korg, &ny), aldre)?;
                Ok(korg.vanlig_sokvag(&ny).display().to_string())
            });
            Some(utfall(svar.map(Some)))
        }))
    }

    /// Raderar filer för gott. Det går inte att ångra, så användaren måste ha
    /// svarat ja på en egen fråga först.
    pub fn radera(
        &self,
        nr: &[usize],
        villkor: &Villkor,
        loggmapp: &Path,
        fortsatt: &dyn Fn(Framsteg) -> bool,
    ) -> Result<Rapport, Vec<Hinder>> {
        self.gor(nr, villkor, loggmapp, fortsatt, Slag::Radering, |post| {
            radera::fil(&self.korgar[post.korg], &post.plats, &post.uppgift())
        })
    }

    /// Posterna med de här numren, om deras mappar får användas.
    fn valda(&self, nr: &[usize], villkor: &Villkor) -> Result<Vec<&Korgpost>, Vec<Hinder>> {
        // En gång var, även om samma nummer kommer två gånger.
        let valda: BTreeMap<_, _> = nr
            .iter()
            .filter_map(|nr| Some((*nr, self.poster.get(*nr)?)))
            .collect();
        let valda: Vec<_> = valda.into_values().collect();
        if valda.is_empty() {
            return Err(hela(Text::ny("Inget är valt", "Nothing is selected")));
        }
        let pa_sidan = |till| valda.iter().any(|post| post.till == till);
        self.mappar.far_anvandas(villkor, pa_sidan)?;
        Ok(valda)
    }

    fn borja(
        &self,
        valda: &[&Korgpost],
        loggmapp: &Path,
        slag: Slag,
        ersatter: bool,
    ) -> Result<Tillfalle, Vec<Hinder>> {
        let filer = valda.iter().map(|post| Rad::Fil {
            sokvag: post.sokvag.clone(),
            till: post.till,
            storlek: post.storlek,
            ersatter,
            fran: None,
            mapp: false,
        });
        Tillfalle::borja(loggmapp, &self.mappar, slag, None, filer.collect())
    }

    fn gor(
        &self,
        nr: &[usize],
        villkor: &Villkor,
        loggmapp: &Path,
        fortsatt: &dyn Fn(Framsteg) -> bool,
        slag: Slag,
        gor: impl Fn(&Korgpost) -> Result<(), Text>,
    ) -> Result<Rapport, Vec<Hinder>> {
        let valda = self.valda(nr, villkor)?;
        let nu = self.borja(&valda, loggmapp, slag, false)?;
        Ok(nu.kor(&self.mappar, valda.len(), fortsatt, |nr| {
            let post = valda[nr];
            let svar = gor(post);
            if svar.is_ok() {
                radera::stada(&self.korgar[post.korg], &post.plats);
            }
            Some(utfall(svar.map(|()| None)))
        }))
    }

    /// Öppnar Utforskaren med filen markerad.
    pub fn visa_i_utforskaren(&self, nr: usize) -> Result<(), Text> {
        let post = self.poster.get(nr).ok_or_else(borta)?;
        karna::visa_i_utforskaren(&self.korgar[post.korg].vanlig_sokvag(&post.plats))
            .map_err(|_| borta())
    }

    /// Öppnar Utforskaren med papperskorgen för en sida markerad.
    pub fn visa_mappen(&self, till: Till) -> Result<(), Text> {
        karna::visa_i_utforskaren(&self.mappar.korg(till).korgens_sokvag()).map_err(|_| {
            Text::ny(
                "Papperskorgen skapas först när en fil hamnar i den",
                "The recycle bin is created when the first file goes into it",
            )
        })
    }
}

/// Filen som en dold Mac-fil hör till: `._bild.jpg` hör till `bild.jpg`.
fn hor_ihop(plats: &Path) -> Option<PathBuf> {
    let namn = plats.file_name()?.to_str()?.strip_prefix("._")?;
    Some(plats.with_file_name(namn))
}

struct Fil {
    plats: PathBuf,
    storlek: u64,
    andrad: u64,
    skapad: u64,
}

impl Korgpost {
    fn uppgift(&self) -> Filuppgift {
        Filuppgift {
            storlek: self.storlek,
            andrad: self.andrad,
        }
    }
}

fn lagg_till(korgar: &mut Vec<Korg>, mapp: Diskkalla, till: Till, aldre: bool) {
    match korgar
        .iter_mut()
        .find(|korg| korg.mapp.overlapp(&mapp) == Overlapp::SammaMapp)
    {
        Some(korg) if korg.sidor.contains(&till) => {}
        Some(korg) => korg.sidor.push(till),
        None => korgar.push(Korg {
            mapp,
            sidor: vec![till],
            aldre,
        }),
    }
}

/// Varifrån filerna i "Bildsynk undanlagt" kom, enligt rapporten från samma
/// tid. Rapporten måste handla om just den här mappen.
fn ur_rapporten(loggmapp: &Path, tid: &str, korg: &Diskkalla) -> HashMap<String, Ursprung> {
    let Ok(rapport) = las_utan_angrade(loggmapp, tid) else {
        return HashMap::new();
    };
    let ersatta = rapport.filer.into_iter().filter_map(|fil| {
        let plats = korg.vanlig_sokvag(&i_korgen(tid, &fil.sokvag));
        let undanlagd = fil.utfall?.undanlagd?;
        (Path::new(&undanlagd) == plats).then(|| {
            let rot = match fil.till {
                Till::Kallan => &rapport.kalla,
                Till::Malet => &rapport.mal,
            };
            let ursprung = Ursprung {
                rot: rot.clone(),
                sokvag: fil.sokvag.clone(),
                orsak: Orsak::Ersatt,
            };
            (fil.sokvag, ursprung)
        })
    });
    ersatta.collect()
}
