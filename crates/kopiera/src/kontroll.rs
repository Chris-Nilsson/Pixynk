//! Spärrarna: vad som måste stämma innan något kopieras.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(windows)]
use std::path::Prefix;
use std::path::{Component, Path, PathBuf};

use karna::filter::{alltid_dold, PAPPERSKORG};
use karna::kalla::{namnnyckel, Diskkalla, Kalla, Lasfel, Overlapp, Tid, Typ};
use karna::plan::{kontrollera_namn, Filuppgift, Plan, Planpost, Rot, Till};
use karna::skriv;
use karna::text::Text;
use serde::Serialize;

use crate::disk::pa_natverket;
use crate::papperskorg::Korgplats;
use crate::tillfalle::{rot, sida};

/// Lämnas ledigt på varje disk.
const MARGINAL: u64 = 100 << 20;

/// Vilka mappar som aldrig får användas. Appen spärrar inga mappar sedan
/// version 1.0; proven använder spärren för att visa att den håller.
pub struct Granser(Vec<PathBuf>);

/// Vad användaren har valt för två mappar, i ordningen källan och målet.
#[derive(Clone, Debug, Default)]
pub struct Villkor {
    /// Om mappen får ligga på nätverket.
    pub natverk: [bool; 2],
    /// Mappen som papperskorgen ska ligga i, om användaren har valt en.
    pub korg: [Option<PathBuf>; 2],
    /// Mapparna som användaren valde dem. Sparas i rapporten, så att valen
    /// går att slå upp när en kopiering ska ångras.
    pub valda: [String; 2],
}

impl Granser {
    pub fn inga() -> Self {
        Self(Vec::new())
    }

    /// Säger ifrån redan innan användaren har valt filer. Svaret är om källan
    /// och målet ligger på nätverket. Allt kontrolleras igen av `kontrollera`.
    pub fn granska(&self, kalla: &Path, mal: &Path) -> Result<[bool; 2], Text> {
        let ((kalla, a), (mal, b)) = (self.oppna(kalla)?, self.oppna(mal)?);
        skilda(&kalla, &mal)?;
        Ok([a, b])
    }

    #[cfg(test)]
    pub(crate) fn prov(arkiv: &Path) -> Self {
        Self(vec![arkiv.to_owned()])
    }

    /// Öppnar en mapp som får användas, och svarar om den ligger på nätverket.
    pub(crate) fn oppna(&self, sokvag: &Path) -> Result<(Diskkalla, bool), Text> {
        self.utanfor_arkivet(sokvag)?;
        let natverk = pa_natverket(sokvag)?;
        let kalla = Diskkalla::ny(sokvag).map_err(|e| {
            Text::av(|s| {
                skriv!(
                    s,
                    "{} kan inte öppnas: {}",
                    "{} cannot be opened: {}",
                    sokvag.display(),
                    e.0.pa(s)
                )
            })
        })?;
        // En länk eller en enhetsbokstav kan leda någon annanstans.
        let verklig = kalla.vanlig_sokvag(Path::new(""));
        self.utanfor_arkivet(&verklig)?;
        let natverk = pa_natverket(&verklig)? || natverk;
        // Samma mapp kan också nås på ett helt annat sätt.
        if self.nagot_arkiv(natverk, |a| a.overlapp(&kalla) != Overlapp::Inget) {
            return Err(sparrad());
        }
        Ok((kalla, natverk))
    }

    /// Om `galler` svarar ja för ett arkiv som går att öppna.
    fn nagot_arkiv(&self, natverk: bool, galler: impl Fn(&Diskkalla) -> bool) -> bool {
        self.0
            .iter()
            .filter(|arkiv| natverk == (Delar::ny(arkiv).plats == Plats::Natverk))
            .any(|arkiv| Diskkalla::ny(arkiv).is_ok_and(|arkiv| galler(&arkiv)))
    }

    /// Om en papperskorg får ligga i mappen. Den får ligga bredvid arkivet,
    /// men aldrig i det.
    pub(crate) fn far_ha_korg(&self, mapp: &Diskkalla) -> Result<(), Text> {
        let korg = mapp.vanlig_sokvag(Path::new(PAPPERSKORG));
        self.inte_i_arkivet(&korg)?;
        if self.nagot_arkiv(pa_natverket(&korg)?, |arkiv| arkiv.innehaller(mapp)) {
            return Err(sparrad());
        }
        Ok(())
    }

    pub(crate) fn utanfor_arkivet(&self, sokvag: &Path) -> Result<(), Text> {
        if Delar::ny(sokvag).namn.iter().any(|namn| alltid_dold(namn)) {
            return Err(Text::ny(
                "Papperskorgar och undanlagda filer används aldrig till kopiering",
                "Recycle bins and set-aside files are never used for copying",
            ));
        }
        self.inte_i_arkivet(sokvag)
    }

    fn inte_i_arkivet(&self, sokvag: &Path) -> Result<(), Text> {
        let delar = Delar::ny(sokvag);
        for arkiv in &self.0 {
            if delar.hor_till(&Delar::ny(arkiv), &|rest| sokvag.join(rest).is_dir()) {
                return Err(sparrad());
            }
        }
        Ok(())
    }
}

fn sparrad() -> Text {
    Text::ny(
        "Mappen är spärrad för kopiering",
        "The folder is blocked for copying",
    )
}

pub(crate) fn skilda(kalla: &Diskkalla, mal: &Diskkalla) -> Result<(), Text> {
    if kalla.overlapp(mal) == Overlapp::Inget {
        return Ok(());
    }
    Err(Text::ny(
        "Källa och Mål är samma mapp, eller så ligger den ena i den andra",
        "Source and Target are the same folder, or one is inside the other",
    ))
}

#[derive(Debug, PartialEq, Eq)]
enum Plats {
    /// Bokstaven. På Mac är alla diskar en plats, eftersom de har namn.
    Disk(u8),
    /// En NAS kan ha flera namn, så servern jämförs inte.
    Natverk,
    #[cfg(windows)]
    Annan,
}

/// En sökväg som plats och namn. På nätverket är delningen det första namnet.
struct Delar {
    plats: Plats,
    namn: Vec<String>,
}

impl Delar {
    #[cfg(windows)]
    fn ny(sokvag: &Path) -> Self {
        let mut plats = Plats::Annan;
        let mut namn = Vec::new();
        for del in sokvag.components() {
            match del {
                Component::Prefix(prefix) => match prefix.kind() {
                    Prefix::Disk(b) | Prefix::VerbatimDisk(b) => {
                        plats = Plats::Disk(b.to_ascii_uppercase());
                    }
                    Prefix::UNC(_, delning) | Prefix::VerbatimUNC(_, delning) => {
                        plats = Plats::Natverk;
                        namn.push(namnnyckel(delning));
                    }
                    _ => {}
                },
                Component::Normal(del) => namn.push(namnnyckel(del)),
                _ => {}
            }
        }
        Self { plats, namn }
    }

    #[cfg(not(windows))]
    fn ny(sokvag: &Path) -> Self {
        let mut namn: Vec<_> = sokvag
            .components()
            .filter_map(|del| match del {
                Component::Normal(del) => Some(namnnyckel(del)),
                _ => None,
            })
            .collect();
        if pa_natverket(sokvag) != Ok(true) {
            return Self {
                plats: Plats::Disk(0),
                namn,
            };
        }
        // Delningen är namnet efter /Volumes.
        if namn.first().is_some_and(|forsta| forsta == "volumes") {
            namn.remove(0);
        }
        Self {
            plats: Plats::Natverk,
            namn,
        }
    }

    /// Om sökvägen är arkivet, ligger i det eller ovanför det. Hellre en
    /// mapp för mycket än en för lite: disken kan ha fått en annan bokstav,
    /// och NAS:en kan ha andra namn och delningar. `finns` svarar om en mapp
    /// finns under den här.
    fn hor_till(&self, arkiv: &Self, finns: &dyn Fn(PathBuf) -> bool) -> bool {
        let (namn, hela) = (&self.namn, &arkiv.namn[..]);
        let sista = &hela[hela.len() - 1..];
        if self.plats == arkiv.plats && (namn.starts_with(hela) || hela.starts_with(namn)) {
            return true;
        }
        let natverk = self.plats == Plats::Natverk;
        if natverk != (arkiv.plats == Plats::Natverk) {
            return false;
        }
        let hogst_upp = namn.len() <= usize::from(natverk);
        namn.starts_with(sista)
            || (hela.len() > 1 && namn.windows(hela.len()).any(|del| del == hela))
            || (hogst_upp
                && [sista, hela]
                    .iter()
                    .any(|rest| finns(rest.iter().collect())))
    }
}

/// Något som gör att inget kopieras.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hinder {
    /// Filen det gäller. Saknas när hela planen berörs.
    pub sokvag: Option<String>,
    pub orsak: Text,
}

pub(crate) fn hela(orsak: Text) -> Vec<Hinder> {
    vec![Hinder {
        sokvag: None,
        orsak,
    }]
}

/// Källan och målet, öppnade och med var sin papperskorg. Listorna har källan
/// först.
#[derive(Debug)]
pub(crate) struct Mappar {
    pub sidor: [Diskkalla; 2],
    pub korgar: [Korgplats; 2],
    pub natverk: [bool; 2],
    pub valda: [String; 2],
}

impl Mappar {
    /// Nekar arkivet och mappar som hör ihop. `far_anvandas` måste också
    /// svara ja innan något ändras.
    pub fn oppna(
        [kalla, mal]: [&Path; 2],
        granser: &Granser,
        villkor: &Villkor,
    ) -> Result<Self, Vec<Hinder>> {
        let oppna = |sokvag: &Path| {
            granser.oppna(sokvag).map_err(|orsak| {
                vec![Hinder {
                    sokvag: Some(sokvag.display().to_string()),
                    orsak,
                }]
            })
        };
        let (kalla, kallan_natverk) = oppna(kalla)?;
        let (mal, malet_natverk) = oppna(mal)?;
        skilda(&kalla, &mal).map_err(hela)?;
        let korg = |sida: &Diskkalla, vald: &Option<PathBuf>| {
            Korgplats::for_sidan(granser, sida, vald.as_deref()).map_err(hela)
        };
        Ok(Self {
            korgar: [
                korg(&kalla, &villkor.korg[0])?,
                korg(&mal, &villkor.korg[1])?,
            ],
            natverk: [kallan_natverk, malet_natverk],
            valda: villkor.valda.clone(),
            sidor: [kalla, mal],
        })
    }

    /// Kräver användarens ja för varje sida på nätverket som används.
    pub fn far_anvandas(
        &self,
        villkor: &Villkor,
        anvands: impl Fn(Till) -> bool,
    ) -> Result<(), Vec<Hinder>> {
        for till in [Till::Kallan, Till::Malet] {
            let nr = sida(till);
            if self.natverk[nr] && !villkor.natverk[nr] && anvands(till) {
                return Err(self.hinder(
                    till,
                    Text::ny(
                        "Nätverksmappen är inte tillåten. Kryssa i rutan för den",
                        "The network folder is not allowed. Tick its box",
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Kräver att mapparna ligger på samma diskar som förut.
    pub fn samma_diskar(&self, volymer: [u32; 2]) -> Result<(), Vec<Hinder>> {
        for till in [Till::Kallan, Till::Malet] {
            if self.sida(till).volym() != volymer[sida(till)] {
                return Err(self.hinder(
                    till,
                    Text::ny(
                        "En annan disk finns nu på samma plats",
                        "A different drive is now in the same place",
                    ),
                ));
            }
        }
        Ok(())
    }

    fn hinder(&self, till: Till, orsak: Text) -> Vec<Hinder> {
        vec![Hinder {
            sokvag: Some(rot(self.sida(till))),
            orsak,
        }]
    }

    pub fn sida(&self, till: Till) -> &Diskkalla {
        &self.sidor[sida(till)]
    }

    /// Papperskorgen för en sida. Filer som ersätts där hamnar i den.
    pub fn korg(&self, till: Till) -> &Korgplats {
        &self.korgar[sida(till)]
    }

    /// Om båda mapparna fortfarande går att nå.
    pub fn svarar(&self) -> bool {
        self.sidor.iter().all(|sida| sida.kontrollera_rot().is_ok())
    }
}

/// En plan som stämmer med hur mapparna ser ut just nu.
#[derive(Debug)]
pub struct Forberedd {
    pub(crate) poster: Vec<Planpost>,
    pub(crate) mappar: Mappar,
}

/// Öppnar mapparna i en plan, utan att titta på filerna.
pub(crate) fn oppna_plan(
    rotter: [&Rot; 2],
    tom: bool,
    granser: &Granser,
    villkor: &Villkor,
    anvands: impl Fn(Till) -> bool,
) -> Result<Mappar, Vec<Hinder>> {
    if tom {
        return Err(hela(Text::ny("Inget är valt", "Nothing is selected")));
    }
    let mappar = Mappar::oppna(rotter.map(|rot| Path::new(&rot.sokvag)), granser, villkor)?;
    mappar.far_anvandas(villkor, anvands)?;
    mappar.samma_diskar(rotter.map(|rot| rot.volym))?;
    Ok(mappar)
}

pub fn kontrollera(
    plan: Plan,
    granser: &Granser,
    villkor: &Villkor,
) -> Result<Forberedd, Vec<Hinder>> {
    let forberedd = Forberedd {
        mappar: oppna_plan(
            [&plan.kalla, &plan.mal],
            plan.poster.is_empty(),
            granser,
            villkor,
            |_| true,
        )?,
        poster: plan.poster,
    };
    forberedd.stammer()?;
    Ok(forberedd)
}

impl Forberedd {
    /// Sidan som filerna kopieras från och sidan de kopieras till.
    pub(crate) fn sidor(&self, till: Till) -> (&Diskkalla, &Diskkalla) {
        let [kalla, mal] = &self.mappar.sidor;
        match till {
            Till::Malet => (kalla, mal),
            Till::Kallan => (mal, kalla),
        }
    }

    pub(crate) fn poster_till(&self, till: Till) -> impl Iterator<Item = &Planpost> {
        self.poster.iter().filter(move |p| p.till == till)
    }

    /// Kontrollerar alla filer mot planen. Görs om direkt före kopieringen.
    pub(crate) fn stammer(&self) -> Result<(), Vec<Hinder>> {
        let mut hinder = Vec::new();
        let mut sedda = BTreeSet::new();
        for post in &self.poster {
            let orsak = if !sedda.insert(platsnyckel(&post.sokvag)) {
                Err(Text::ny(
                    "Filen finns flera gånger i planen",
                    "The file is in the plan more than once",
                ))
            } else {
                self.post_stammer(post)
            };
            if let Err(orsak) = orsak {
                hinder.push(Hinder {
                    sokvag: Some(post.sokvag.clone()),
                    orsak,
                });
            }
        }
        for sida in &self.mappar.sidor {
            if let Err(Lasfel(orsak)) = sida.kontrollera_rot() {
                hinder.push(Hinder {
                    sokvag: None,
                    orsak,
                });
            }
        }
        if hinder.is_empty() {
            self.far_plats(&|sida| sida.ledigt())?;
            return Ok(());
        }
        Err(hinder)
    }

    fn post_stammer(&self, post: &Planpost) -> Result<(), Text> {
        kontrollera_namn(&post.sokvag)?;
        let sokvag = Path::new(&post.sokvag);
        if sokvag.iter().any(|del| alltid_dold(&namnnyckel(del))) {
            return Err(Text::ny(
                "Papperskorgar och undanlagda filer kopieras aldrig",
                "Recycle bins and set-aside files are never copied",
            ));
        }
        let (fran, till) = self.sidor(post.till);
        if post.mapp {
            let ar_mapp = |typ| matches!(typ, Some(Typ::Mapp));
            if !ar_mapp(fran.uppgift(sokvag).map_err(|e| e.0)?) {
                return Err(Text::ny(
                    "Mappen finns inte längre",
                    "The folder no longer exists",
                ));
            }
            let dar = till.uppgift(sokvag).map_err(|e| e.0)?;
            return if dar.is_none() || ar_mapp(dar) {
                Ok(())
            } else {
                Err(Text::ny(
                    "Det finns en fil där mappen ska ligga",
                    "There is a file where the folder should go",
                ))
            };
        }
        match fran.uppgift(sokvag).map_err(|e| e.0)? {
            Some(Typ::Fil {
                bara_i_molnet: true,
                ..
            }) => Err(Text::ny(
                "Filen finns bara i molnet",
                "The file is only in the cloud",
            )),
            Some(typ) if ar(&typ, &post.fil) => Ok(()),
            None => Err(Text::ny(
                "Filen finns inte längre",
                "The file no longer exists",
            )),
            Some(_) => Err(Text::ny(
                "Filen har ändrats sedan jämförelsen",
                "The file has changed since the comparison",
            )),
        }?;
        match (till.uppgift(sokvag).map_err(|e| e.0)?, &post.ersatter) {
            (None, None) => Ok(()),
            (Some(typ), Some(vantad)) if ar(&typ, vantad) => Ok(()),
            (Some(_), None) => Err(Text::ny(
                "Det finns nu en fil där kopian ska ligga",
                "There is now a file where the copy should go",
            )),
            (None, Some(_)) => Err(Text::ny(
                "Filen som skulle ersättas finns inte längre",
                "The file to be replaced no longer exists",
            )),
            (Some(_), Some(_)) => Err(Text::ny(
                "Filen som ska ersättas har ändrats sedan jämförelsen",
                "The file to be replaced has changed since the comparison",
            )),
        }
    }

    /// Den ersatta filen ligger kvar på samma disk, så allt nytt tar plats.
    pub(crate) fn far_plats(
        &self,
        ledigt: &dyn Fn(&Diskkalla) -> Result<u64, Lasfel>,
    ) -> Result<(), Vec<Hinder>> {
        let mut behov: BTreeMap<u32, (&Diskkalla, u64)> = BTreeMap::new();
        for post in &self.poster {
            let (_, till) = self.sidor(post.till);
            let disk = behov.entry(till.volym()).or_insert((till, MARGINAL));
            disk.1 = disk.1.saturating_add(post.fil.storlek);
        }
        for (disk, behov) in behov.values() {
            let hinder = |orsak| {
                vec![Hinder {
                    sokvag: Some(disk.vanlig_sokvag(Path::new("")).display().to_string()),
                    orsak,
                }]
            };
            let ledigt = ledigt(disk).map_err(|e| hinder(e.0))?;
            if ledigt < *behov {
                let mb = |byte: u64| byte.div_ceil(1 << 20);
                return Err(hinder(Text::av(|s| {
                    skriv!(
                        s,
                        "Disken har inte plats. Det behövs {} MB och finns {} MB",
                        "The drive is too full. {} MB is needed and {} MB is available",
                        mb(*behov),
                        ledigt >> 20
                    )
                })));
            }
        }
        Ok(())
    }
}

pub(crate) fn ar(typ: &Typ, vantad: &Filuppgift) -> bool {
    matches!(typ, Typ::Fil { storlek, andrad, .. }
        if *storlek == vantad.storlek && *andrad == Tid(vantad.andrad))
}

fn platsnyckel(sokvag: &str) -> String {
    namnnyckel(sokvag.as_ref())
}
