//! Kommandona för kopieringen och papperskorgen. Allt arbete görs i `kopiera`, och ingen annan
//! del av Pixynk får använda den.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use karna::plan::{Planpost, Till};
use karna::skriv;
use karna::text::Text;
use karna::volym::enheter;
use kopiera::rapport::{Fil, Slag};
use kopiera::{
    angra, flytta_hit, granska_korgar, kontrollera, rapport, ta_bort_tomma, Framsteg, Granser,
    Hinder, Orsak, Papperskorg, Provkord, Rapport, Rclone, Villkor,
};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::State;
use tjanst::korning::{self, Svar as Resultat};
use tjanst::korningar::{self, Korningspost};
use tjanst::lager::{Lager, Sida};
use tjanst::minne::Kanda;
use tjanst::pausade::{self, Pausad, Pauskopiering};
use tjanst::planering::{rotter, tillaten_flytt, tillaten_plan, Val};
use tjanst::profil::{Mappar, Profil};
use tjanst::schema::{self, Anda, Korning, Parfiler, Parkorning, Paus, Steg};

use crate::foljare::{self, Foljare};
use crate::kommandon::{self, i_bakgrunden, App};

/// Så många hinder visas i fönstret.
const MAX_HINDER: usize = 500;

/// Så många händelser skickas till fönstret i taget.
const MAX_HANDELSER: usize = 5000;

pub struct Kopiering {
    /// Mappen med rclone.exe, bredvid programmet.
    rclone: PathBuf,
    loggar: PathBuf,
    lager: Lager,
    /// Planen som är provkörd och får kopieras. Används en enda gång.
    planerad: Mutex<Option<Planerad>>,
    /// Papperskorgen som fönstret visar, så att det bara behöver ange nummer.
    korg: Mutex<Korgvisning>,
    /// Finns medan filer kopieras, flyttas eller raderas.
    pagar: Mutex<Option<Arc<Pagar>>>,
}

struct Planerad {
    provkord: Provkord,
    /// Profilen med bara det här paret.
    profil: Profil,
    /// Det som var pausat, om det här är en fortsättning.
    fore: Option<Fore>,
}

struct Fore {
    pausad: Pausad,
    /// Det som jämförelsen redan visade.
    nu: Parkorning,
    /// Kopiorna som jämförelsen verifierade.
    verifierade: Vec<String>,
}

#[derive(Default)]
struct Korgvisning {
    /// Räknas upp varje gång, så att nummer ur en äldre lista aldrig används.
    version: u64,
    visad: Option<(Mappar, Arc<Papperskorg>)>,
}

#[derive(Default)]
struct Pagar {
    gjort: Mutex<Gjort>,
    avbryt: AtomicBool,
    /// Om användaren vill kunna fortsätta efter avbrottet.
    pausa: AtomicBool,
    vill_stanga: AtomicBool,
}

/// Det som har hänt hittills. Filerna anges med sin plats i planen.
#[derive(Default)]
struct Gjort {
    verifierar: bool,
    byte: u64,
    fil: Option<(usize, u64)>,
    handelser: Vec<Handelse>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Handelse {
    Kopierad(usize),
    Fel(String),
    Verifierad { nr: usize, fel: Option<Text> },
}

impl Gjort {
    fn framsteg(&mut self, framsteg: Framsteg) {
        match framsteg {
            Framsteg::Kopierar { byte, fil } => {
                self.byte = byte;
                self.fil = fil;
            }
            Framsteg::Verifierar { byte, fil } => {
                self.verifierar = true;
                self.byte = byte;
                self.fil = Some(fil);
            }
            Framsteg::Kopierad(nr) => self.handelser.push(Handelse::Kopierad(nr)),
            Framsteg::Fel(fel) => self.handelser.push(Handelse::Fel(fel)),
            Framsteg::Verifierad(nr, fel) => {
                self.handelser.push(Handelse::Verifierad { nr, fel });
            }
        }
    }
}

fn las<T>(las: &Mutex<T>) -> MutexGuard<'_, T> {
    las.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Kopiering {
    /// Om något kopieras, ångras eller ändras i papperskorgen just nu, i det
    /// här eller ett annat program.
    pub fn upptagen(&self) -> bool {
        las(&self.pagar).is_some() || matches!(self.lager.las_ensam(LAS), Ok(None))
    }

    pub fn ny(rclone: PathBuf, loggar: PathBuf, lager: Lager) -> Arc<Self> {
        Arc::new(Self {
            rclone,
            loggar,
            lager,
            planerad: Mutex::default(),
            korg: Mutex::default(),
            pagar: Mutex::default(),
        })
    }

    /// Svarar ja om fönstret måste vara kvar, och låter det säga varför.
    pub fn vill_stanga(&self) -> bool {
        let pagar = las(&self.pagar);
        if let Some(pagar) = &*pagar {
            pagar.vill_stanga.store(true, Relaxed);
        }
        pagar.is_some()
    }

    fn visad_korg(&self, version: u64) -> Result<(Mappar, Arc<Papperskorg>), Text> {
        let korg = las(&self.korg);
        match &korg.visad {
            Some(visad) if korg.version == version => Ok(visad.clone()),
            _ => Err(Text::ny(
                "Papperskorgen har ändrats. Öppna den igen",
                "The recycle bin has changed. Open it again",
            )),
        }
    }

    /// Kör `gor`, som är det enda som ändrar filer så länge. Fönstret kan
    /// fråga hur det går och avbryta.
    fn ensam(
        &self,
        gor: impl FnOnce(&dyn Fn(Framsteg) -> bool) -> Result<Rapport, Vec<Hinder>>,
    ) -> Result<Svar, Text> {
        self.ensam_eller_paus(gor).map(|(svar, _)| svar)
    }

    /// Svarar också om användaren pausade.
    fn ensam_eller_paus(
        &self,
        gor: impl FnOnce(&dyn Fn(Framsteg) -> bool) -> Result<Rapport, Vec<Hinder>>,
    ) -> Result<(Svar, bool), Text> {
        let (svar, pausad) = self.med_las(gor)?;
        let svar = match svar {
            Ok(rapport) => Svar::Klar(Box::new(rapport)),
            Err(mut hinder) => {
                hinder.truncate(MAX_HINDER);
                Svar::Stoppad(hinder)
            }
        };
        Ok((svar, pausad))
    }

    fn med_las<T>(
        &self,
        gor: impl FnOnce(&dyn Fn(Framsteg) -> bool) -> T,
    ) -> Result<(T, bool), Text> {
        let pagar = Arc::new(Pagar::default());
        {
            let mut plats = las(&self.pagar);
            if plats.is_some() {
                return Err(upptagen(&self.lager, true));
            }
            *plats = Some(Arc::clone(&pagar));
        }
        // Lämnar platsen även om något kraschar.
        let _klar = Lamnar(&self.pagar);
        // Schemat kan ha startat programmet en gång till.
        let Some(_las) = self.lager.las_ensam(LAS)? else {
            return Err(upptagen(&self.lager, false));
        };
        let svar = gor(&|framsteg| {
            las(&pagar.gjort).framsteg(framsteg);
            !pagar.avbryt.load(Relaxed)
        });
        Ok((svar, pagar.pausa.load(Relaxed)))
    }
}

/// Upptagen medan filer kopieras, flyttas eller raderas, i vilket program det
/// än är.
const LAS: &str = "andrar.las";

/// Hur det gick utan användaren.
#[derive(Default)]
pub struct Gjorda {
    /// Pekar ut rapporten. Tom om det inte fanns något att göra.
    pub rapport: String,
    /// Raderna i resultatet som är klara.
    pub klara: Vec<usize>,
    pub misslyckade: usize,
    /// Raderna som är kopierade men inte verifierade.
    pub overifierade: Vec<usize>,
    /// Så många blev det aldrig tid för.
    pub hann_inte: usize,
}

impl Gjorda {
    /// `val` är i samma ordning som filerna i rapporten.
    fn ny(rapport: &Rapport, val: &[Val], hoppade: usize) -> Self {
        let rader = |slag: fn(&Fil) -> bool| -> Vec<_> {
            (rapport.filer.iter().zip(val))
                .filter(|(fil, _)| slag(fil))
                .map(|(_, val)| val.rad)
                .collect()
        };
        let klara = rader(Fil::klar);
        let overifierade = rader(Fil::overifierad);
        let hann_inte = rader(|fil| fil.utfall.is_none()).len();
        let ovriga = klara.len() + overifierade.len() + hann_inte;
        Self {
            rapport: rapport.tid.clone(),
            misslyckade: rapport.filer.len() - ovriga + hoppade,
            klara,
            overifierade,
            hann_inte,
        }
    }
}

impl Kopiering {
    /// Kopierar för schemat, med samma kontroller som annars. Filer som inte går
    /// att kopiera hoppas över.
    pub fn kopiera_sjalv(
        &self,
        lager: &Lager,
        svar: &Resultat,
        par: usize,
        mut val: Vec<Val>,
        foljare: &Foljare,
        fortsatt: &dyn Fn() -> bool,
    ) -> Result<Gjorda, Text> {
        let rclone = Rclone::i(&self.rclone)?;
        let fore = val.len();
        let (provkord, mappar) = sjalv(lager, svar, par, &mut val, &rclone)?;
        let hoppade = fore - val.len();
        let poster = provkord.poster().to_vec();
        // Går det inte att minnas att kopiorna är overifierade görs inga.
        Kanda::las(lager, &mappar)?.ska_kopieras(lager, &poster)?;
        let svar = self.ensam(|framsteg| {
            let filer = foljare::filer(&poster);
            foljare.kopierar(filer, poster.iter().filter(|post| post.mapp).count());
            provkord.kopiera(&rclone, &self.loggar, &|steg| {
                match &steg {
                    Framsteg::Kopierar { byte, fil } => foljare.klart(Steg::Kopierar, *byte, *fil),
                    Framsteg::Verifierar { byte, fil } => {
                        foljare.klart(Steg::Verifierar, *byte, Some(*fil));
                    }
                    Framsteg::Kopierad(nr) | Framsteg::Verifierad(nr, _) if !poster[*nr].mapp => {
                        foljare.fil_klar();
                    }
                    Framsteg::Kopierad(_) | Framsteg::Verifierad(..) | Framsteg::Fel(_) => {}
                }
                framsteg(steg) && fortsatt()
            })
        });
        minns_kopior(lager, &mappar, &svar, &poster);
        match svar? {
            Svar::Klar(rapport) => Ok(Gjorda::ny(&rapport, &val, hoppade)),
            Svar::Stoppad(hinder) => Err(forsta(hinder)),
        }
    }

    /// Lägger filer som är raderade på den andra sidan i papperskorgen.
    pub fn rensa_sjalv(
        &self,
        lager: &Lager,
        svar: &Resultat,
        par: usize,
        val: &[Val],
        foljare: &Foljare,
        fortsatt: &dyn Fn() -> bool,
    ) -> Result<Gjorda, Text> {
        let (plan, mappar) = tillaten_flytt(svar, lager, par, val)?;
        let villkor = villkor(lager, &mappar);
        foljare.rensar(foljare::filer(&plan.poster));
        let granser = Granser::inga();
        let svar = self.ensam(|framsteg| {
            flytta_hit(
                plan,
                Orsak::Raderad,
                &granser,
                &villkor,
                &self.loggar,
                &|steg| {
                    foljare.fil_klar();
                    framsteg(steg) && fortsatt()
                },
            )
        })?;
        match svar {
            Svar::Klar(rapport) => {
                // Återställs de senare är de nya filer.
                andra_minnet(lager, &mappar, &rapport, |k, l, p| k.glom(l, p));
                Ok(Gjorda::ny(&rapport, val, 0))
            }
            Svar::Stoppad(hinder) => Err(forsta(hinder)),
        }
    }

    /// Tar bort tomma mappar som saknas på den andra sidan. Svarar med dem som
    /// verkligen togs bort.
    pub fn ta_bort_mappar(
        &self,
        lager: &Lager,
        svar: &Resultat,
        par: usize,
        tomma: &[(Till, String)],
    ) -> Result<Vec<(Till, String)>, Text> {
        let (Some([kalla, mal]), false) = (rotter(svar, par), tomma.is_empty()) else {
            return Ok(Vec::new());
        };
        let mappar = &svar.profil.par[par];
        let tillatet = lager.tillatet(mappar);
        if !tillatet.kopiering || !tillatet.papperskorg {
            return Ok(Vec::new());
        }
        let villkor = villkor(lager, mappar);
        let borta = self
            .med_las(|_| ta_bort_tomma([&kalla, &mal], tomma, &Granser::inga(), &villkor))?
            .0
            .map_err(forsta)?;
        let platser = borta.iter().map(|(_, mapp)| mapp.as_str());
        let _ = Kanda::las(lager, mappar).and_then(|mut kanda| kanda.glom(lager, platser));
        Ok(borta)
    }
}

/// Kontrollerar och provkör utan att fråga. Filer som inte går att kopiera tas
/// bort ur `val`.
fn sjalv(
    lager: &Lager,
    svar: &Resultat,
    par: usize,
    val: &mut Vec<Val>,
    rclone: &Rclone,
) -> Result<(Provkord, Mappar), Text> {
    loop {
        let (plan, mappar) = tillaten_plan(svar, lager, par, val)?;
        let sokvagar: Vec<_> = plan.poster.iter().map(|p| p.sokvag.clone()).collect();
        let hinder = match kontrollera(plan, &Granser::inga(), &villkor(lager, &mappar)) {
            Ok(forberedd) => return Ok((forberedd.provkor(rclone).map_err(forsta)?, mappar)),
            Err(hinder) => hinder,
        };
        let berorda: HashSet<_> = hinder.iter().filter_map(|h| h.sokvag.clone()).collect();
        let fore = val.len();
        let mut kvar = sokvagar.iter().map(|sokvag| !berorda.contains(sokvag));
        val.retain(|_| kvar.next().unwrap_or(false));
        // Rör det hela planen, eller varje fil, går inget att kopiera.
        if val.len() == fore || val.is_empty() || hinder.iter().any(|h| h.sokvag.is_none()) {
            return Err(forsta(hinder));
        }
    }
}

/// De verifierade kopiorna är nu lika originalen. Ändras eller raderas en av dem
/// senare vet schemat vilken sida det var. Resten av det som kan ha blivit
/// kopierat läser nästa jämförelse.
fn minns_kopior(lager: &Lager, mappar: &Mappar, svar: &Result<Svar, Text>, poster: &[Planpost]) {
    let filer = match svar {
        Ok(Svar::Klar(rapport)) => &*rapport.filer,
        // Inget kopierades.
        _ => &[],
    };
    let filer = filer.iter().map(Some).chain(std::iter::repeat(None));
    let alla: Vec<_> = filer.zip(poster).collect();
    let _ = Kanda::las(lager, mappar).and_then(|mut kanda| {
        let gjordes = |fil: &Option<&Fil>| fil.is_some_and(|fil| fil.utfall.is_some());
        kanda.blev_inte(
            (alla.iter())
                .filter(|(fil, _)| !gjordes(fil))
                .map(|(_, p)| *p),
        );
        let klara = alla.iter().filter(|(fil, _)| fil.is_some_and(Fil::klar));
        kanda.lagg(lager, klara.map(|(_, post)| *post))
    });
}

/// Filerna i en lista över sådant som väntar kan vara åtgärdade nu.
fn atgardade(lager: &Lager, valda: &[String; 2], rapport: &Rapport) {
    let klara = rapport.filer.iter().filter(|fil| fil.klar());
    let _ = schema::atgardade(lager, valda, klara.map(|fil| fil.sokvag.as_str()));
}

/// Ändrar minnet av filerna som `rapport` lyckades med.
fn andra_minnet(
    lager: &Lager,
    mappar: &Mappar,
    rapport: &Rapport,
    gor: impl FnOnce(&mut Kanda, &Lager, Vec<&str>) -> Result<(), Text>,
) {
    let klara = rapport.filer.iter().filter(|fil| fil.klar());
    let klara = klara.map(|fil| fil.sokvag.as_str()).collect();
    let _ = Kanda::las(lager, mappar).and_then(|mut kanda| gor(&mut kanda, lager, klara));
}

struct Lamnar<'a>(&'a Mutex<Option<Arc<Pagar>>>);

impl Drop for Lamnar<'_> {
    fn drop(&mut self) {
        *las(self.0) = None;
    }
}

/// Det som användaren har valt för två mappar.
fn villkor(lager: &Lager, mappar: &Mappar) -> Villkor {
    Villkor {
        natverk: lager.tillatet(mappar).natverk,
        korg: [Sida::Kalla, Sida::Mal].map(|sida| {
            let vald = lager.korgplatser(mappar, sida).pop()?;
            (!vald.is_empty()).then(|| vald.into())
        }),
        valda: [&mappar.a, &mappar.b].map(|mapp| mapp.sokvag.clone()),
    }
}

fn sokvagar(mappar: &Mappar) -> [&Path; 2] {
    [&mappar.a, &mappar.b].map(|mapp| Path::new(&mapp.sokvag))
}

/// Det första hindret som en enda text.
fn forsta(hinder: Vec<Hinder>) -> Text {
    (hinder.into_iter().next()).map_or_else(Text::default, |hinder| hinder.orsak)
}

type Tillstand<'a> = State<'a, Arc<Kopiering>>;

#[derive(Serialize)]
pub struct Kopieringsval {
    /// Om användaren har slagit på kopiering mellan mapparna.
    pa: bool,
    /// Om användaren har tillåtit flytt till papperskorgen.
    papperskorg: bool,
    /// Var papperskorgen för källan och för målet ligger eller skapas.
    korgar: Option<[String; 2]>,
    /// Varför det inte går att slå på.
    hinder: Option<Text>,
    /// Mapparna på nätverket, som var och en måste tillåtas för sig.
    natverk: Vec<Natverksval>,
}

#[derive(Serialize)]
pub struct Natverksval {
    sida: Sida,
    sokvag: String,
    pa: bool,
}

/// Om källan och målet ligger på nätverket, eller varför de inte får användas.
fn granska(mappar: &Mappar) -> Result<[bool; 2], Text> {
    let [kalla, mal] = sokvagar(mappar);
    Granser::inga().granska(kalla, mal)
}

#[tauri::command]
pub async fn kopieringsval(
    app: kommandon::Tillstand<'_>,
    mappar: Mappar,
) -> Result<Kopieringsval, Text> {
    i_bakgrunden(&app, move |app| {
        let (pa_natverket, hinder) = match granska(&mappar) {
            Ok(natverk) => (natverk, None),
            Err(hinder) => ([false; 2], Some(hinder)),
        };
        let tillatet = app.lager.tillatet(&mappar);
        let korgar = granska_korgar(
            sokvagar(&mappar),
            &Granser::inga(),
            &villkor(&app.lager, &mappar),
        );
        let sidor = [(Sida::Kalla, &mappar.a), (Sida::Mal, &mappar.b)];
        Ok(Kopieringsval {
            pa: tillatet.kopiering,
            papperskorg: tillatet.papperskorg,
            korgar: korgar.ok(),
            hinder,
            natverk: sidor
                .into_iter()
                .zip(pa_natverket.into_iter().zip(tillatet.natverk))
                .filter(|(_, (finns, _))| *finns)
                .map(|((sida, mapp), (_, pa))| Natverksval {
                    sida,
                    sokvag: mapp.sokvag.clone(),
                    pa,
                })
                .collect(),
        })
    })
    .await
}

#[tauri::command]
pub async fn tillat_kopiering(
    app: kommandon::Tillstand<'_>,
    mappar: Mappar,
    pa: bool,
) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        if pa {
            granska(&mappar)?;
        }
        app.lager.tillat_kopiering(&mappar, pa)
    })
    .await
}

#[tauri::command]
pub async fn tillat_papperskorg(
    app: kommandon::Tillstand<'_>,
    mappar: Mappar,
    pa: bool,
) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        if pa {
            granska(&mappar)?;
        }
        app.lager.tillat_papperskorg(&mappar, pa)
    })
    .await
}

/// Väljer mappen som papperskorgen ska ligga i, eller den vanliga platsen.
/// Filer i den gamla papperskorgen ligger kvar där och visas fortfarande.
#[tauri::command]
pub async fn valj_korgplats(
    app: kommandon::Tillstand<'_>,
    mappar: Mappar,
    sida: Sida,
    plats: Option<String>,
) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        let plats = plats.unwrap_or_default();
        let mut villkor = villkor(&app.lager, &mappar);
        villkor.korg = [None, None];
        villkor.korg[sida as usize] = (!plats.is_empty()).then(|| plats.clone().into());
        granska_korgar(sokvagar(&mappar), &Granser::inga(), &villkor).map_err(forsta)?;
        app.lager.valj_korgplats(&mappar, sida, &plats)
    })
    .await
}

/// Tillåter kopiering med en av mapparna, som ligger på nätverket.
#[tauri::command]
pub async fn tillat_natverk(
    app: kommandon::Tillstand<'_>,
    mappar: Mappar,
    sida: Sida,
    pa: bool,
) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        if pa {
            granska(&mappar)?;
        }
        app.lager.tillat_natverk(&mappar, sida, pa)
    })
    .await
}

/// Säger vad det är som pågår. `har` är sant om det pågår i det här programmet.
fn upptagen(lager: &Lager, har: bool) -> Text {
    if schema::kors(lager) {
        let id = schema::forlopp(lager).map(|forlopp| forlopp.id);
        let profiler = lager.profiler().unwrap_or_default();
        let schema = (profiler.iter().flat_map(|profil| &profil.scheman))
            .find(|schema| Some(&schema.id) == id.as_ref());
        if let Some(schema) = schema {
            let namn = match &*schema.namn {
                "" => format!("{:02}:{:02}", schema.timme, schema.minut),
                namn => namn.to_owned(),
            };
            return Text::av(|s| {
                skriv!(
                    s,
                    "Schemat {namn} körs just nu. Vänta tills det är klart, eller pausa det på startsidan",
                    "The schedule {namn} is running now. Wait until it has finished, or pause it on the start page"
                )
            });
        }
    }
    match har {
        true => Text::ny(
            "En kopiering, en ångring eller en ändring i papperskorgen pågår redan. Vänta tills den är klar",
            "A copying, an undo or a change in the recycle bin is already running. Wait until it has finished",
        ),
        false => Text::ny(
            "Pixynk kopierar eller ändrar i papperskorgen i ett annat fönster eller i bakgrunden. Vänta tills det är klart",
            "Pixynk is copying or changing the recycle bin in another window or in the background. Wait until it has finished",
        ),
    }
}

fn ingen_plan() -> Text {
    Text::ny("Välj Kopiera igen", "Choose Copy again")
}

/// Gör en plan av det som är markerat, kontrollerar varje fil och provkör.
/// Ändrar inget. Ger det som hindrar kopieringen, eller en tom lista.
#[tauri::command]
pub async fn forbered_kopiering(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    par: usize,
    val: Vec<Val>,
) -> Result<Vec<Hinder>, Text> {
    if las(&kopiering.pagar).is_some() {
        return Err(upptagen(&kopiering.lager, true));
    }
    *las(&kopiering.planerad) = None;
    let (plan, villkor, profil) = i_bakgrunden(&app, move |app| {
        let svar = app.svar()?;
        let (plan, mappar) = tillaten_plan(&svar, &app.lager, par, &val)?;
        let villkor = villkor(&app.lager, &mappar);
        let profil = Profil {
            par: vec![mappar],
            ..svar.profil.clone()
        };
        Ok((plan, villkor, profil))
    })
    .await?;
    i_bakgrunden(&kopiering, move |kopiering| {
        let rclone = Rclone::i(&kopiering.rclone)?;
        let provkord = kontrollera(plan, &Granser::inga(), &villkor)
            .and_then(|forberedd| forberedd.provkor(&rclone));
        Ok(match provkord {
            Ok(provkord) => {
                *las(&kopiering.planerad) = Some(Planerad {
                    provkord,
                    profil,
                    fore: None,
                });
                Vec::new()
            }
            Err(mut hinder) => {
                hinder.truncate(MAX_HINDER);
                hinder
            }
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Svar {
    Klar(Box<Rapport>),
    /// Något stämde inte, så inget har ändrats.
    Stoppad(Vec<Hinder>),
}

/// Hur en kopiering slutade.
#[derive(Serialize)]
pub struct Kopierat {
    svar: Svar,
    /// Pekar ut rapporten över allt, om kopieringen har varit pausad.
    korning: Option<String>,
    pausad: bool,
}

/// Kopierar planen som förbereddes senast.
#[tauri::command]
pub async fn kopiera(app: Tillstand<'_>) -> Result<Kopierat, Text> {
    i_bakgrunden(&app, move |app| {
        let planerad = las(&app.planerad).take().ok_or_else(ingen_plan)?;
        app.kopiera_planerad(planerad)
    })
    .await
}

/// Vad som är kvar av en pausad kopiering, när filerna är jämförda igen.
#[derive(Serialize)]
pub struct Fortsattning {
    /// Tom om inget är kvar att kopiera.
    plan: Vec<Planpost>,
    mappar: [String; 2],
    /// Pekar ut rapporten, om allt redan är klart.
    korning: String,
}

/// Jämför filerna som är kvar av en pausad kopiering, och förbereder den.
/// Ändrar inget i mapparna. Filer som är ändrade sedan pausen hoppas över.
#[tauri::command]
pub async fn fortsatt_kopiering(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    id: String,
) -> Result<Fortsattning, Text> {
    if las(&kopiering.pagar).is_some() {
        return Err(upptagen(&kopiering.lager, true));
    }
    let kopiering = Arc::clone(&kopiering);
    i_bakgrunden(&app, move |app| kopiering.fortsatt(app, &id)).await
}

impl Kopiering {
    fn fortsatt(&self, app: &App, id: &str) -> Result<Fortsattning, Text> {
        *las(&self.planerad) = None;
        let jamfor = app.borja_jamfora()?;
        let lager = &app.lager;
        let pausad = pausade::las(lager, id)?;
        let profil = pausad.profil.clone();
        let (Some(kopiering), Some(mappar)) = (&pausad.kopiering, profil.par.first().cloned())
        else {
            return Err(ingen_plan());
        };
        let platser: Vec<_> = kopiering.poster.iter().map(|p| p.sokvag.clone()).collect();
        // Kopiorna från före pausen läses först, och det är det som syns.
        jamfor.styrning.efter_paus();
        let par = korning::kor_valda(
            &profil,
            Some(&[platser]),
            &enheter(),
            lager,
            app.exiftool.as_ref(),
            &jamfor.styrning,
        );
        let svar = Resultat { profil, par };
        let mut kvar = pausade::kvar(&svar, &kopiering.poster)?;
        Kanda::las(lager, &mappar)?.lagg(lager, &kvar.lika)?;
        let onskade = kvar.val.len();
        let provkord = match onskade {
            0 => None,
            _ => {
                jamfor.styrning.visa_text(Text::ny(
                    "Kontrollerar filerna som är kvar att kopiera",
                    "Checking the files that are left to copy",
                ));
                let rclone = Rclone::i(&self.rclone)?;
                Some(sjalv(lager, &svar, 0, &mut kvar.val, &rclone)?.0)
            }
        };
        drop(jamfor);
        // Bara kopior som den här kopieringen gjorde räknas som verifierade.
        // Det som någon annan har kopierat under pausen är bara lika. En paus
        // från en äldre version vet inte vilka kopiorna var.
        let egna: HashSet<&str> = kopiering.overifierade.iter().map(String::as_str).collect();
        let egen = |post: &&Planpost| egna.is_empty() || egna.contains(post.sokvag.as_str());
        let lika = kvar.lika.iter().filter(|post| !post.mapp).filter(egen);
        let verifierade: Vec<_> = lika.map(|post| post.sokvag.clone()).collect();
        let sokvagar = [&mappar.a, &mappar.b].map(|mapp| mapp.sokvag.clone());
        let nu = Parkorning {
            mappar: sokvagar.clone(),
            efterat: verifierade.len(),
            misslyckade: onskade - kvar.val.len(),
            andrade: kvar.andrade.len(),
            titta: !kvar.andrade.is_empty(),
            jamford: true,
            ..Parkorning::default()
        };
        let fore = Fore {
            pausad,
            nu,
            verifierade,
        };
        let plan = match provkord {
            Some(provkord) => {
                let plan = provkord.poster().to_vec();
                *las(&self.planerad) = Some(Planerad {
                    provkord,
                    profil: svar.profil,
                    fore: Some(fore),
                });
                plan
            }
            None => {
                self.avsluta(svar.profil, Some(fore), Parkorning::default(), None)?;
                Vec::new()
            }
        };
        Ok(Fortsattning {
            plan,
            mappar: sokvagar,
            korning: id.to_owned(),
        })
    }

    fn kopiera_planerad(&self, planerad: Planerad) -> Result<Kopierat, Text> {
        let Planerad {
            provkord,
            profil,
            fore,
        } = planerad;
        let mappar = &profil.par[0];
        let rclone = Rclone::i(&self.rclone)?;
        let poster = provkord.poster().to_vec();
        // Går det inte att minnas att kopiorna är overifierade görs inga.
        Kanda::las(&self.lager, mappar)?.ska_kopieras(&self.lager, &poster)?;
        let svar =
            self.ensam_eller_paus(|fortsatt| provkord.kopiera(&rclone, &self.loggar, fortsatt));
        let (svar, pausad) = match svar {
            Ok((svar, pausad)) => (Ok(svar), pausad),
            Err(fel) => (Err(fel), false),
        };
        minns_kopior(&self.lager, mappar, &svar, &poster);
        let svar = svar?;
        let Svar::Klar(rapport) = &svar else {
            return Ok(Kopierat {
                svar,
                korning: None,
                pausad: false,
            });
        };
        atgardade(&self.lager, &rapport.valda, rapport);
        let kvar: Vec<_> = (rapport.filer.iter().zip(poster))
            .filter(|(fil, _)| !fil.klar())
            .map(|(fil, post)| (post, fil.overifierad()))
            .collect();
        let pausad = pausad && rapport.lage == rapport::Lage::Avbruten && !kvar.is_empty();
        if !pausad && fore.is_none() {
            return Ok(Kopierat {
                svar,
                korning: None,
                pausad,
            });
        }
        let nu = raknat(rapport);
        let kvar = pausad.then(|| Kvar::ny(kvar));
        let id = self.avsluta(profil, fore, nu, kvar)?;
        Ok(Kopierat {
            svar,
            korning: Some(id),
            pausad,
        })
    }

    /// Sparar rapporten över en kopiering som är pausad, eller som har varit det.
    fn avsluta(
        &self,
        profil: Profil,
        fore: Option<Fore>,
        mut nu: Parkorning,
        kvar: Option<Kvar>,
    ) -> Result<String, Text> {
        let lager = &self.lager;
        let (mut id, mut borjade) = (schema::nytt_id(), schema::klockan());
        let mut verifierade = Vec::new();
        if let Some(fore) = fore {
            id = fore.pausad.id;
            if nu.jamford {
                nu.misslyckade += fore.nu.misslyckade;
                nu.titta |= fore.nu.titta;
            }
            nu.lagg_till(fore.nu);
            if let Some(kopiering) = fore.pausad.kopiering {
                borjade = kopiering.borjade;
                nu.lagg_till(kopiering.gjort);
            }
            verifierade = fore.verifierade;
        }
        let paus = kvar.as_ref().map(|kvar| {
            // Är allt kopierat är det verifieringen som är kvar.
            let (steg, filer, byte, att_verifiera, verifiera_byte) = match kvar.filer {
                0 => (
                    Steg::Verifierar,
                    kvar.overifierade.len(),
                    kvar.verifiera_byte,
                    0,
                    0,
                ),
                n => {
                    let overifierade = kvar.overifierade.len();
                    (
                        Steg::Kopierar,
                        n,
                        kvar.byte,
                        overifierade,
                        kvar.verifiera_byte,
                    )
                }
            };
            Paus {
                nar: schema::klockan(),
                steg,
                par: 1,
                antal_par: 1,
                filer,
                byte,
                att_verifiera,
                verifiera_byte,
                anda: Anda::Nej,
            }
        });
        let korning = Korning {
            id: id.clone(),
            borjade: borjade.clone(),
            klar: paus.is_none().then(schema::klockan),
            pausad: paus.clone(),
            par: vec![nu.clone()],
        };
        let post = Korningspost {
            id: id.clone(),
            schema: None,
            profil: profil.namn.clone(),
            korning,
        };
        let filer = Parfiler {
            mappar: nu.mappar.clone(),
            verifierade,
            ..Parfiler::default()
        };
        korningar::spara(lager, post, vec![filer])?;
        match paus.zip(kvar) {
            Some((paus, kvar)) => {
                let kopiering = Pauskopiering {
                    borjade,
                    poster: kvar.poster,
                    filer: kvar.filer,
                    byte: kvar.byte,
                    overifierade: kvar.overifierade,
                    verifiera_byte: kvar.verifiera_byte,
                    gjort: nu,
                };
                let pausad = Pausad {
                    id: id.clone(),
                    profil,
                    nar: paus.nar,
                    kopiering: Some(kopiering),
                };
                pausade::spara(lager, pausad)?;
            }
            None => pausade::ta_bort(lager, &id)?,
        }
        Ok(id)
    }
}

/// Det som är kvar när en kopiering pausas.
struct Kvar {
    poster: Vec<Planpost>,
    /// Kvar att kopiera.
    filer: usize,
    byte: u64,
    /// Kopierade men inte verifierade.
    overifierade: Vec<String>,
    verifiera_byte: u64,
}

impl Kvar {
    /// Varje post, och om den är kopierad men inte verifierad.
    fn ny(kvar: Vec<(Planpost, bool)>) -> Self {
        let mut ut = Self {
            poster: Vec::new(),
            filer: 0,
            byte: 0,
            overifierade: Vec::new(),
            verifiera_byte: 0,
        };
        for (post, overifierad) in kvar {
            match (post.mapp, overifierad) {
                (true, _) => {}
                (false, true) => {
                    ut.overifierade.push(post.sokvag.clone());
                    ut.verifiera_byte += post.fil.storlek;
                }
                (false, false) => {
                    ut.filer += 1;
                    ut.byte += post.fil.storlek;
                }
            }
            ut.poster.push(post);
        }
        ut
    }
}

/// Räknar det som hände i en kopiering.
fn raknat(rapport: &Rapport) -> Parkorning {
    let antal = |vad: &dyn Fn(&Fil) -> bool| rapport.filer.iter().filter(|f| vad(f)).count();
    let misslyckade = antal(&|f| f.utfall.is_some() && !f.klar() && !f.overifierad());
    Parkorning {
        mappar: rapport.valda.clone(),
        kopierade: antal(&|f| f.klar() && !f.mapp),
        ersatta: antal(&|f| f.klar() && f.ersatter),
        nya_mappar: antal(&|f| f.klar() && f.mapp),
        misslyckade,
        overifierade: antal(&Fil::overifierad),
        overifierade_ersatta: antal(&|f| f.overifierad() && f.ersatter),
        titta: misslyckade > 0,
        rapporter: vec![rapport.tid.clone()],
        jamford: true,
        ..Parkorning::default()
    }
}

/// Ångrar filer i en sparad rapport. Kräver att kopiering fortfarande är
/// tillåten mellan mapparna.
#[tauri::command]
pub async fn angra_kopiering(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    tid: String,
    nr: Vec<usize>,
) -> Result<Svar, Text> {
    let loggar = kopiering.loggar.clone();
    let (rapport, villkor, mappar) = i_bakgrunden(&app, move |app| {
        let rapport = rapport::las(&loggar, &tid)?;
        let mappar = app.lager.tillatna_mappar(&rapport.valda).ok_or_else(|| {
            Text::ny(
                "Kopiering är avstängd för mapparna. Tillåt den igen för att kunna ångra",
                "Copying is turned off for the folders. Allow it again to be able to undo",
            )
        })?;
        Ok((rapport, villkor(&app.lager, &mappar), mappar))
    })
    .await?;
    i_bakgrunden(&kopiering, move |app| {
        let granser = Granser::inga();
        let svar =
            app.ensam(|fortsatt| angra(&rapport, &nr, &granser, &villkor, &app.loggar, fortsatt))?;
        if let Svar::Klar(angring) = &svar {
            andra_minnet(&app.lager, &mappar, angring, |k, l, p| k.osaker(l, p));
        }
        Ok(svar)
    })
    .await
}

/// Flyttar det som är valt i resultatet till papperskorgen. `till` i varje val
/// är sidan som filen ligger på.
#[tauri::command]
pub async fn flytta_till_papperskorgen(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    par: usize,
    val: Vec<Val>,
) -> Result<Svar, Text> {
    let (plan, villkor) = i_bakgrunden(&app, move |app| {
        let (plan, mappar) = tillaten_flytt(&*app.svar()?, &app.lager, par, &val)?;
        Ok((plan, villkor(&app.lager, &mappar)))
    })
    .await?;
    i_bakgrunden(&kopiering, move |app| {
        let granser = Granser::inga();
        let svar = app.ensam(|fortsatt| {
            flytta_hit(plan, Orsak::Vald, &granser, &villkor, &app.loggar, fortsatt)
        })?;
        if let Svar::Klar(rapport) = &svar {
            atgardade(&app.lager, &villkor.valda, rapport);
        }
        Ok(svar)
    })
    .await
}

#[derive(Serialize)]
pub struct Korgsvar {
    /// Skickas med tillbaka tillsammans med numren på filerna.
    version: u64,
    #[serde(flatten)]
    korg: Arc<Papperskorg>,
}

/// Läser papperskorgarna för två mappar. Ändrar inget.
#[tauri::command]
pub async fn papperskorg(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    mappar: Mappar,
) -> Result<Korgsvar, Text> {
    las_korgen(&app, &kopiering, mappar).await
}

/// Papperskorgen för mapparna i en sparad rapport. `None` om de inte är tillåtna
/// längre.
#[tauri::command]
pub async fn rapportkorg(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    tid: String,
) -> Result<Option<Korgsvar>, Text> {
    let loggar = kopiering.loggar.clone();
    let mappar = i_bakgrunden(&app, move |app| {
        let rapport = rapport::las(&loggar, &tid)?;
        let mappar = app.lager.tillatna_mappar(&rapport.valda);
        Ok(mappar.filter(|mappar| app.lager.tillatet(mappar).papperskorg))
    })
    .await?;
    match mappar {
        Some(mappar) => las_korgen(&app, &kopiering, mappar).await.map(Some),
        None => Ok(None),
    }
}

async fn las_korgen(
    app: &kommandon::Tillstand<'_>,
    kopiering: &Tillstand<'_>,
    mappar: Mappar,
) -> Result<Korgsvar, Text> {
    let (mappar, villkor, tidigare) = i_bakgrunden(app, move |app| {
        let tidigare = [Sida::Kalla, Sida::Mal].map(|sida| {
            let platser = app.lager.korgplatser(&mappar, sida).into_iter();
            platser
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
                .collect()
        });
        let villkor = villkor(&app.lager, &mappar);
        Ok((mappar, villkor, tidigare))
    })
    .await?;
    i_bakgrunden(kopiering, move |app| {
        let granser = Granser::inga();
        let korg = Papperskorg::las(
            sokvagar(&mappar),
            &granser,
            &villkor,
            &tidigare,
            &app.loggar,
        )
        .map_err(forsta)?;
        let korg = Arc::new(korg);
        let mut visning = las(&app.korg);
        visning.version += 1;
        visning.visad = Some((mappar, Arc::clone(&korg)));
        Ok(Korgsvar {
            version: visning.version,
            korg,
        })
    })
    .await
}

/// Papperskorgen som visas, och det som användaren har tillåtit för den.
async fn tillaten_korg(
    app: &kommandon::Tillstand<'_>,
    kopiering: &Tillstand<'_>,
    version: u64,
) -> Result<(Arc<Papperskorg>, Villkor, Mappar), Text> {
    let (mappar, korg) = kopiering.visad_korg(version)?;
    i_bakgrunden(app, move |app| {
        if !app.lager.tillatet(&mappar).papperskorg {
            return Err(Text::ny(
                "Papperskorgen är avstängd för de här mapparna",
                "The recycle bin is turned off for these folders",
            ));
        }
        Ok((korg, villkor(&app.lager, &mappar), mappar))
    })
    .await
}

#[tauri::command]
pub async fn aterstall(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    version: u64,
    nr: Vec<usize>,
) -> Result<Svar, Text> {
    let (korg, villkor, mappar) = tillaten_korg(&app, &kopiering, version).await?;
    i_bakgrunden(&kopiering, move |app| {
        let svar = app.ensam(|fortsatt| korg.aterstall(&nr, &villkor, &app.loggar, fortsatt))?;
        if let Svar::Klar(rapport) = &svar {
            andra_minnet(&app.lager, &mappar, rapport, |k, l, p| k.glom(l, p));
        }
        Ok(svar)
    })
    .await
}

/// Lägger tillbaka filer som ersattes, och lägger de nya i papperskorgen.
#[tauri::command]
pub async fn byt_tillbaka(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    version: u64,
    nr: Vec<usize>,
) -> Result<Svar, Text> {
    let (korg, villkor, mappar) = tillaten_korg(&app, &kopiering, version).await?;
    i_bakgrunden(&kopiering, move |app| {
        let svar = app.ensam(|fortsatt| korg.byt_tillbaka(&nr, &villkor, &app.loggar, fortsatt))?;
        if let Svar::Klar(rapport) = &svar {
            andra_minnet(&app.lager, &mappar, rapport, |k, l, p| k.osaker(l, p));
        }
        Ok(svar)
    })
    .await
}

/// Raderar filer för gott. Fönstret har redan frågat användaren.
#[tauri::command]
pub async fn radera(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    version: u64,
    nr: Vec<usize>,
) -> Result<Svar, Text> {
    let (korg, villkor, _) = tillaten_korg(&app, &kopiering, version).await?;
    i_bakgrunden(&kopiering, move |app| {
        app.ensam(|fortsatt| korg.radera(&nr, &villkor, &app.loggar, fortsatt))
    })
    .await
}

/// Visar en fil i papperskorgen i Utforskaren.
#[tauri::command]
pub async fn visa_korgfil(app: Tillstand<'_>, version: u64, nr: usize) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        app.visad_korg(version)?.1.visa_i_utforskaren(nr)
    })
    .await
}

/// Visar papperskorgen för en sida i Utforskaren.
#[tauri::command]
pub async fn visa_korgmapp(app: Tillstand<'_>, version: u64, sida: Till) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        app.visad_korg(version)?.1.visa_mappen(sida)
    })
    .await
}

#[derive(Serialize)]
pub struct Lage {
    verifierar: bool,
    byte: u64,
    fil: Option<(usize, u64)>,
    /// Det som har hänt sedan den senaste frågan.
    handelser: Vec<Handelse>,
    vill_stanga: bool,
}

/// Hur långt kopieringen har kommit. Fönstret har redan sett `sedda` händelser.
#[tauri::command]
pub fn kopieringslage(app: Tillstand<'_>, sedda: usize) -> Option<Lage> {
    las(&app.pagar).as_ref().map(|pagar| {
        let gjort = las(&pagar.gjort);
        Lage {
            verifierar: gjort.verifierar,
            byte: gjort.byte,
            fil: gjort.fil,
            handelser: gjort
                .handelser
                .iter()
                .skip(sedda)
                .take(MAX_HANDELSER)
                .cloned()
                .collect(),
            vill_stanga: pagar.vill_stanga.load(Relaxed),
        }
    })
}

/// Med `pausa` går det att fortsätta senare.
#[tauri::command]
pub fn avbryt_kopiering(app: Tillstand<'_>, pausa: bool) {
    if let Some(pagar) = las(&app.pagar).as_ref() {
        pagar.pausa.store(pausa, Relaxed);
        pagar.avbryt.store(true, Relaxed);
    }
}

/// En rad bland de tidigare rapporterna.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rapportrad {
    Korning(Box<Korningspost>),
    Rapport(String, Slag),
}

/// De sparade rapporterna och vad de handlar om, den nyaste först. En rapport
/// som ingår i en körning visas bara där.
#[tauri::command]
pub async fn rapporter(app: Tillstand<'_>) -> Result<Vec<Rapportrad>, Text> {
    i_bakgrunden(&app, |app| {
        let korningar = korningar::lista(&app.lager);
        let ingar: HashSet<_> = (korningar.iter())
            .flat_map(|post| &post.korning.par)
            .flat_map(|par| par.rapporter.clone())
            .collect();
        let mut rader: Vec<_> = (rapport::lista(&app.loggar)?.into_iter())
            .filter(|(tid, _)| !ingar.contains(tid))
            .map(|(tid, slag)| (tid.replace('.', ":"), Rapportrad::Rapport(tid, slag)))
            .collect();
        for post in korningar {
            let tid = post.korning.borjade.clone();
            rader.push((tid, Rapportrad::Korning(Box::new(post))));
        }
        rader.sort_by(|(a, _), (b, _)| b.cmp(a));
        Ok(rader.into_iter().map(|(_, rad)| rad).collect())
    })
    .await
}

#[derive(Serialize)]
pub struct Korningsrapport {
    #[serde(flatten)]
    post: Korningspost,
    /// Om användaren stoppade körningen.
    stoppad: bool,
    /// Filerna som inte syns i rapporterna.
    filer: Vec<Parfiler>,
    /// Rapporterna för varje par av mappar.
    rapporter: Vec<Vec<Rapport>>,
}

/// Rapporten över en hel körning.
#[tauri::command]
pub async fn las_korning(app: Tillstand<'_>, id: String) -> Result<Korningsrapport, Text> {
    i_bakgrunden(&app, move |app| {
        let (post, filer) = korningar::las(&app.lager, &id)?;
        let las = |par: &Parkorning| {
            (par.rapporter.iter())
                .filter_map(|tid| rapport::las(&app.loggar, tid).ok())
                .collect()
        };
        let stoppad = Some(schema::stoppad());
        Ok(Korningsrapport {
            stoppad: post.korning.par.iter().any(|par| par.besked == stoppad),
            rapporter: post.korning.par.iter().map(las).collect(),
            post,
            filer,
        })
    })
    .await
}

/// Jämför filen som ersattes med den som ersatte den.
#[tauri::command]
pub async fn jamfor_versioner(
    app: kommandon::Tillstand<'_>,
    kopiering: Tillstand<'_>,
    tid: String,
    nr: usize,
) -> Result<Response, Text> {
    let loggar = kopiering.loggar.clone();
    i_bakgrunden(&app, move |app| {
        let [gammal, ny] = rapport::las(&loggar, &tid)?.versioner(nr)?;
        app.visa_versioner(korning::versioner([&gammal, &ny], app.exiftool.as_ref())?)
    })
    .await
}

#[tauri::command]
pub async fn las_rapport(app: Tillstand<'_>, tid: String) -> Result<Rapport, Text> {
    i_bakgrunden(&app, move |app| rapport::las(&app.loggar, &tid)).await
}

/// Visar en fil ur en rapport i Utforskaren. Fönstret anger aldrig en sökväg.
#[tauri::command]
pub async fn visa_fil(
    app: Tillstand<'_>,
    tid: String,
    nr: usize,
    undanlagd: bool,
) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        rapport::las(&app.loggar, &tid)?.visa_i_utforskaren(nr, undanlagd)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::thread;

    use testdata::{Testmapp, AR_2010, AR_2025};
    use tjanst::profil::Mapp;

    use super::*;

    struct Prov {
        mapp: Testmapp,
        app: Arc<App>,
        kopiering: Arc<Kopiering>,
        profil: Profil,
    }

    impl Prov {
        fn ny() -> Self {
            let mapp = Testmapp::ny();
            let sida = |namn: &str| Mapp {
                sokvag: mapp.mapp(namn).display().to_string(),
                volym: None,
            };
            let par = Mappar {
                a: sida("Källa"),
                b: sida("Mål"),
                urval: BTreeMap::new(),
            };
            let lager = Lager::ny(mapp.rot().join("App"));
            lager.tillat_kopiering(&par, true).unwrap();
            let profil = Profil {
                par: vec![par],
                ..Profil::ny()
            };
            let rclone = std::env::var_os("BILDSYNK_RCLONE").expect("BILDSYNK_RCLONE saknas");
            let loggar = mapp.rot().join("Loggar");
            Self {
                app: App::ny(lager.clone(), None),
                kopiering: Kopiering::ny(rclone.into(), loggar, lager),
                mapp,
                profil,
            }
        }

        fn jamfor(&self) -> Resultat {
            let par = korning::kor(
                &self.profil,
                &enheter(),
                &self.app.lager,
                None,
                &korning::Styrning::default(),
            );
            Resultat {
                profil: self.profil.clone(),
                par,
            }
        }

        /// Alla nya filer i källan.
        fn planera(&self) -> Planerad {
            let svar = self.jamfor();
            let korning::Utfall::Klar(s) = &svar.par[0].utfall else {
                panic!("jämförelsen gick inte");
            };
            let mut val = tjanst::schema::fyll_pa(s).kopiera;
            let rclone = Rclone::i(&self.kopiering.rclone).unwrap();
            let (provkord, _) = sjalv(&self.app.lager, &svar, 0, &mut val, &rclone).unwrap();
            Planerad {
                provkord,
                profil: self.profil.clone(),
                fore: None,
            }
        }

        fn kopiera_och_pausa(&self, planerad: Planerad) -> Kopierat {
            thread::scope(|trad| {
                trad.spawn(|| loop {
                    if let Some(pagar) = las(&self.kopiering.pagar).as_ref() {
                        pagar.pausa.store(true, Relaxed);
                        pagar.avbryt.store(true, Relaxed);
                        return;
                    }
                    thread::yield_now();
                });
                self.kopiering.kopiera_planerad(planerad).unwrap()
            })
        }

        fn lika(&self) -> usize {
            match &self.jamfor().par[0].utfall {
                korning::Utfall::Klar(s) => s.ser_likadana_ut,
                _ => 0,
            }
        }
    }

    #[test]
    fn en_pausad_kopiering_fortsatter_dar_den_slutade() {
        let p = Prov::ny();
        for i in 0..5 {
            (p.mapp).skriv(&format!(r"Källa\{i}.jpg"), &[i; 4000], AR_2010);
        }
        let svar = p.kopiera_och_pausa(p.planera());
        let id = svar.korning.unwrap();
        assert!(svar.pausad);
        let lager = &p.app.lager;
        let sparad = pausade::las(lager, &id).unwrap().kopiering.unwrap();
        // Det som hann kopieras räknas som kvar att verifiera, inte att kopiera.
        let (kopiera, verifiera) = (sparad.filer, sparad.overifierade.len());
        assert_eq!(kopiera + verifiera, 5);
        assert_eq!(sparad.byte + sparad.verifiera_byte, 20_000);
        let paus = rapporten(&p, &id).pausad.unwrap();
        match paus.steg {
            Steg::Kopierar => assert_eq!((paus.filer, paus.att_verifiera), (kopiera, verifiera)),
            _ => assert_eq!((paus.filer, kopiera), (5, 0)),
        }

        // En av filerna ändras under pausen, så den får inte kopieras osedd.
        p.mapp.skriv(r"Källa\4.jpg", b"annan", AR_2025);
        let kvar = p.kopiering.fortsatt(&p.app, &id).unwrap();
        assert!(kvar.plan.iter().all(|post| post.sokvag != "4.jpg"));
        if !kvar.plan.is_empty() {
            let planerad = las(&p.kopiering.planerad).take().unwrap();
            let svar = p.kopiering.kopiera_planerad(planerad).unwrap();
            assert_eq!((svar.korning.as_ref(), svar.pausad), (Some(&id), false));
        }
        assert!(pausade::lista(lager).unwrap().is_empty());
        let korning = rapporten(&p, &id);
        let par = &korning.par[0];
        assert_eq!((par.kopierade, par.andrade), (4, 1), "{korning:?}");
        assert_eq!((par.overifierade, par.misslyckade), (0, 0));
        assert!(korning.klar.is_some() && korning.pausad.is_none());
        assert_eq!(p.lika(), 4);
    }

    #[test]
    fn det_som_nagon_annan_kopierade_under_pausen_raknas_inte() {
        let p = Prov::ny();
        for i in 0..5 {
            (p.mapp).skriv(&format!(r"Källa\{i}.jpg"), &[i; 4000], AR_2010);
        }
        let id = p.kopiera_och_pausa(p.planera()).korning.unwrap();
        let sparad = pausade::las(&p.app.lager, &id).unwrap().kopiering.unwrap();
        // Ett schema kopierar under pausen en fil som inte hann kopieras.
        let annan = (sparad.poster.iter())
            .find(|post| !sparad.overifierade.contains(&post.sokvag))
            .map(|post| post.sokvag.clone());
        let Some(annan) = annan else {
            return;
        };
        let i: u8 = annan.trim_end_matches(".jpg").parse().unwrap();
        (p.mapp).skriv(&format!(r"Mål\{annan}"), &[i; 4000], AR_2010);
        let kvar = p.kopiering.fortsatt(&p.app, &id).unwrap();
        if !kvar.plan.is_empty() {
            let planerad = las(&p.kopiering.planerad).take().unwrap();
            p.kopiering.kopiera_planerad(planerad).unwrap();
        }
        let par = rapporten(&p, &id).par.remove(0);
        assert_eq!(
            (par.kopierade, par.efterat, par.andrade),
            (4, 0, 0),
            "{par:?}"
        );
        assert_eq!(p.lika(), 5);
    }

    fn rapporten(p: &Prov, id: &str) -> Korning {
        korningar::las(&p.app.lager, id).unwrap().0.korning
    }

    #[test]
    fn en_overifierad_kopia_lases_nasta_gang() {
        let p = Prov::ny();
        p.mapp.skriv(r"Källa\a.txt", b"innehall", AR_2010);
        let post = p.planera().provkord.poster().to_vec();
        let minne = || Kanda::las(&p.app.lager, &p.profil.par[0]).unwrap();
        minne().ska_kopieras(&p.app.lager, &post).unwrap();
        // Som om strömmen gick när kopian var fel men hade rätt storlek och tid.
        p.mapp.skriv(r"Mål\a.txt", b"innehzll", AR_2010);
        for _ in 0..2 {
            assert_eq!(p.lika(), 0);
        }
        p.mapp.skriv(r"Mål\a.txt", b"innehall", AR_2010);
        let svar = p.jamfor();
        let korning::Utfall::Klar(s) = &svar.par[0].utfall else {
            panic!("jämförelsen gick inte");
        };
        assert_eq!((s.ser_likadana_ut, s.verifierade.len()), (1, 1));
        // Sedan räcker storlek och tid igen.
        p.mapp.skriv(r"Mål\a.txt", b"innehzll", AR_2010);
        assert_eq!(p.lika(), 1);
    }

    #[test]
    fn versionerna_av_en_ersatt_fil_jamfors() {
        let p = Prov::ny();
        let lager = &p.app.lager;
        lager.tillat_papperskorg(&p.profil.par[0], true).unwrap();
        (p.mapp)
            .skriv(r"Källa\a.txt", b"ny", AR_2025)
            .skriv(r"Mål\a.txt", b"gammal", AR_2010);
        let svar = p.jamfor();
        let mut val = vec![Val {
            rad: 0,
            till: Till::Malet,
        }];
        let rclone = Rclone::i(&p.kopiering.rclone).unwrap();
        let (provkord, _) = sjalv(lager, &svar, 0, &mut val, &rclone).unwrap();
        let planerad = Planerad {
            provkord,
            profil: p.profil.clone(),
            fore: None,
        };
        let svar = p.kopiering.kopiera_planerad(planerad).unwrap();
        let Svar::Klar(rapport) = svar.svar else {
            panic!("kopieringen stoppades");
        };
        let [gammal, ny] = rapport.versioner(0).unwrap();
        let svar = korning::versioner([&gammal, &ny], None).unwrap();
        let korning::Utfall::Klar(s) = &svar.par[0].utfall else {
            panic!("jämförelsen gick inte");
        };
        let rad = &s.rader[0];
        let storlek = |fil: &Option<tjanst::granskning::Version>| fil.as_ref().unwrap().storlek;
        assert_eq!((storlek(&rad.a), storlek(&rad.b)), (Some(6), Some(2)));
        assert_eq!(s.rader.len(), 1);
        p.mapp.ta_bort(r"Mål\a.txt");
        assert!(korning::versioner([&gammal, &ny], None).is_err());
    }
}
