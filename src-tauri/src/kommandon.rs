//! Kommandona som fönstret kan anropa. Allt arbete görs i `tjanst`.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use karna::exiftool::Exiftool;
use karna::kalla::Diskkalla;
use karna::skriv;
use karna::text::{Sprak, Text};
use karna::volym::enheter;
use serde::Serialize;
use tauri::async_runtime::spawn_blocking;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};
use tjanst::granskning::Lika;
use tjanst::korning::{self, Lage, Plats as Filplats, Styrning, Svar, Utfall};
use tjanst::korningar;
use tjanst::lager::Lager;
use tjanst::mappval::{self, Start as Mappstart, Visning};
use tjanst::pausade::{self, Pausad};
use tjanst::profil::{self, Mapp, Mappar, Profil};
use tjanst::rapport::{self, Filformat};
use tjanst::schema::{self, Korning};
use tjanst::skillnad::{Beskrivning, Uppgift};
use tjanst::trad::{self, Grenar};

use crate::{notis, uppgift};

pub struct App {
    pub lager: Lager,
    /// Följer med appen. Saknas om bara `pixynk.exe` har packats upp.
    pub exiftool: Option<Exiftool>,
    /// Finns medan en jämförelse pågår.
    pagar: Mutex<Option<Arc<Styrning>>>,
    /// Det senaste resultatet, som fönstret kan be om bilder ur.
    svar: Mutex<Option<Arc<Svar>>>,
    /// En fil i papperskorgen och den som ersatte den, när de jämförs.
    versioner: Mutex<Option<Arc<Svar>>>,
    /// Om användaren vill kunna fortsätta jämförelsen som avbryts.
    pausa: AtomicBool,
    /// Körningen som fönstret ska visa rapporten över när det öppnas.
    visa: Mutex<Option<String>>,
}

impl App {
    pub fn ny(lager: Lager, exiftool: Option<Exiftool>) -> Arc<Self> {
        Arc::new(Self {
            lager,
            exiftool,
            pagar: Mutex::new(None),
            svar: Mutex::new(None),
            versioner: Mutex::new(None),
            pausa: AtomicBool::new(false),
            visa: Mutex::new(None),
        })
    }

    /// Fönstret börjar med rapporten över en körning.
    pub fn borja_med(&self, korning: &str) {
        let mut visa = self.visa.lock().unwrap_or_else(PoisonError::into_inner);
        *visa = (!korning.is_empty()).then(|| korning.to_owned());
    }

    /// Det senaste resultatet, eller de två versionerna av en ersatt fil.
    fn visat(&self, versioner: bool) -> Result<Arc<Svar>, Text> {
        if !versioner {
            return self.svar();
        }
        let visade = self
            .versioner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        visade.clone().ok_or_else(|| {
            Text::ny(
                "Öppna versionerna från rapporten igen",
                "Open the versions from the report again",
            )
        })
    }

    pub fn visa_versioner(&self, svar: Svar) -> Result<Response, Text> {
        let json = svar.json()?;
        let mut visade = self
            .versioner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *visade = Some(Arc::new(svar));
        Ok(Response::new(json))
    }

    /// Lämnar plats för en jämförelse i taget. Fönstret ser hur den går.
    pub fn borja_jamfora(&self) -> Result<Jamfor<'_>, Text> {
        let mut pagar = self.pagar();
        if pagar.is_some() {
            return Err(Text::ny(
                "En jämförelse pågår redan",
                "A comparison is already running",
            ));
        }
        self.pausa.store(false, Relaxed);
        let styrning = Arc::new(Styrning::default());
        *pagar = Some(Arc::clone(&styrning));
        Ok(Jamfor {
            app: self,
            styrning,
        })
    }

    fn senaste(&self) -> MutexGuard<'_, Option<Arc<Svar>>> {
        self.svar.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn svar(&self) -> Result<Arc<Svar>, Text> {
        self.senaste().clone().ok_or_else(|| {
            Text::ny(
                "Det finns inget resultat. Jämför igen.",
                "There is no result. Compare again.",
            )
        })
    }

    fn pagar(&self) -> MutexGuard<'_, Option<Arc<Styrning>>> {
        self.pagar.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// En jämförelse som pågår, tills den här försvinner.
pub struct Jamfor<'a> {
    app: &'a App,
    pub styrning: Arc<Styrning>,
}

impl Drop for Jamfor<'_> {
    fn drop(&mut self) {
        *self.app.pagar() = None;
    }
}

/// Så höga görs de största bilderna i fönstret.
const MAX_HOJD: u32 = 1600;

pub type Tillstand<'a> = State<'a, Arc<App>>;

/// Kör sådant som kan vänta på en disk utan att fönstret hänger sig.
pub async fn i_bakgrunden<A: Send + Sync + 'static, T: Send + 'static>(
    app: &State<'_, Arc<A>>,
    arbete: impl FnOnce(&A) -> Result<T, Text> + Send + 'static,
) -> Result<T, Text> {
    let app = Arc::clone(app);
    spawn_blocking(move || arbete(&app)).await.map_err(|fel| {
        Text::av(|s| {
            skriv!(
                s,
                "Ett oväntat fel inträffade: {fel}",
                "An unexpected error occurred: {fel}"
            )
        })
    })?
}

#[derive(Serialize)]
pub struct Start {
    version: &'static str,
    ny_profil: Profil,
    /// Körningen vars notis användaren klickade på.
    visa: Option<String>,
}

#[tauri::command]
pub fn start(app: Tillstand<'_>) -> Start {
    let mut visa = app.visa.lock().unwrap_or_else(PoisonError::into_inner);
    Start {
        version: karna::VERSION,
        ny_profil: Profil::ny(),
        visa: visa.take(),
    }
}

#[tauri::command]
pub async fn profiler(app: Tillstand<'_>) -> Result<Vec<Profil>, Text> {
    i_bakgrunden(&app, |app| app.lager.profiler()).await
}

#[tauri::command]
pub async fn spara(
    app: Tillstand<'_>,
    profil: Profil,
    ersatter: Option<String>,
) -> Result<Vec<Profil>, Text> {
    i_bakgrunden(&app, move |app| {
        app.lager.spara(profil, ersatter.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn ta_bort(app: Tillstand<'_>, namn: String) -> Result<Vec<Profil>, Text> {
    i_bakgrunden(&app, move |app| {
        let kvar = app.lager.ta_bort(&namn)?;
        uppgift::uppdatera(&app.lager, false)?;
        Ok(kvar)
    })
    .await
}

#[tauri::command]
pub async fn mappstart(fonster: AppHandle, app: Tillstand<'_>) -> Result<Mappstart, Text> {
    i_bakgrunden(&app, move |_| {
        let platser = fonster.path();
        let egna: Vec<_> = [
            (Text::ny("Skrivbordet", "Desktop"), platser.desktop_dir()),
            (Text::ny("Bilder", "Pictures"), platser.picture_dir()),
        ]
        .into_iter()
        .filter_map(|(namn, mapp)| Some((namn, mapp.ok()?)))
        .filter(|(_, mapp)| mapp.is_dir())
        .collect();
        Ok(mappval::start(
            std::env::var("SystemDrive").ok(),
            &egna,
            &enheter(),
        ))
    })
    .await
}

#[tauri::command]
pub async fn visa_mapp(app: Tillstand<'_>, sokvag: String) -> Result<Visning, Text> {
    i_bakgrunden(&app, move |_| mappval::visa(&sokvag)).await
}

#[tauri::command]
pub async fn valj_mapp(app: Tillstand<'_>, sokvag: String) -> Result<Mapp, Text> {
    i_bakgrunden(&app, move |app| {
        mappval::valj(&sokvag, &enheter(), &app.lager)
    })
    .await
}

/// Undermapparna i en gren. `a` och `b` är grenens sökvägar på varje sida.
#[tauri::command]
pub async fn grenar(
    app: Tillstand<'_>,
    mappar: Mappar,
    filter: Vec<String>,
    nyckel: String,
    a: Vec<String>,
    b: Vec<String>,
) -> Result<Grenar, Text> {
    i_bakgrunden(&app, move |_| {
        let enheter = enheter();
        let oppna = |mapp: &Mapp| -> Result<Diskkalla, Text> {
            korning::oppna(mapp, &enheter, &mut Vec::new())
        };
        let (sida_a, sida_b) = (oppna(&mappar.a)?, oppna(&mappar.b)?);
        let filter = profil::filter(&filter);
        Ok(trad::grenar(&sida_a, &sida_b, &filter, &nyckel, &a, &b))
    })
    .await
}

#[tauri::command]
pub async fn jamfor(
    app: Tillstand<'_>,
    profil: Profil,
    platser: Option<Vec<Vec<String>>>,
) -> Result<Response, Text> {
    i_bakgrunden(&app, move |app| {
        let jamfor = app.borja_jamfora()?;
        *app.senaste() = None;
        let par = korning::kor_valda(
            &profil,
            platser.as_deref(),
            &enheter(),
            &app.lager,
            app.exiftool.as_ref(),
            &jamfor.styrning,
        );
        if platser.is_none() {
            let avbruten = par.iter().any(|par| matches!(par.utfall, Utfall::Avbruten));
            pausade::jamforelse(&app.lager, &profil, avbruten && app.pausa.load(Relaxed))?;
        }
        let svar = Svar { profil, par };
        let json = svar.json()?;
        *app.senaste() = Some(Arc::new(svar));
        Ok(Response::new(json))
    })
    .await
}

#[tauri::command]
pub fn lage(app: Tillstand<'_>) -> Option<Lage> {
    app.pagar().as_ref().map(|styrning| styrning.lage())
}

/// Med `pausa` går det att fortsätta senare.
#[tauri::command]
pub fn avbryt(app: Tillstand<'_>, pausa: bool) {
    if let Some(styrning) = app.pagar().as_ref() {
        app.pausa.store(pausa, Relaxed);
        styrning.avbryt();
    }
}

/// Jämförelserna och kopieringarna som är pausade.
#[tauri::command]
pub async fn pausat(app: Tillstand<'_>) -> Result<Vec<Pausad>, Text> {
    i_bakgrunden(&app, |app| pausade::lista(&app.lager)).await
}

/// Användaren vill inte fortsätta med något som är pausat.
#[tauri::command]
pub async fn stoppa_pausat(app: Tillstand<'_>, id: String) -> Result<Vec<Pausad>, Text> {
    i_bakgrunden(&app, move |app| {
        let pausad = pausade::las(&app.lager, &id)?;
        pausade::ta_bort(&app.lager, &id)?;
        if let Some(kopiering) = pausad.kopiering {
            let mut par = kopiering.gjort;
            par.besked = Some(schema::stoppad());
            let korning = Korning {
                id: id.clone(),
                borjade: kopiering.borjade,
                klar: Some(schema::klockan()),
                pausad: None,
                par: vec![par],
            };
            korningar::avsluta(&app.lager, &id, &korning)?;
        }
        pausade::lista(&app.lager)
    })
    .await
}

/// Filerna som ser likadana ut i ett par. Deras radnummer kommer efter de
/// andra radernas.
#[tauri::command]
pub async fn lika(app: Tillstand<'_>, par: usize) -> Result<Vec<Lika>, Text> {
    i_bakgrunden(&app, move |app| Ok(app.svar()?.lika(par))).await
}

/// Bilden på en rad i resultatet. Tom om det inte finns någon.
#[tauri::command]
pub async fn bild(
    app: Tillstand<'_>,
    plats: Filplats,
    hojd: u32,
    versioner: bool,
) -> Result<Response, Text> {
    i_bakgrunden(&app, move |app| {
        let bild = app
            .visat(versioner)?
            .bild(plats, hojd.min(MAX_HOJD), app.exiftool.as_ref())?;
        Ok(Response::new(bild))
    })
    .await
}

/// Det som står i bilderna på en rad i resultatet, på båda sidor.
#[tauri::command]
pub async fn bilduppgifter(
    app: Tillstand<'_>,
    par: usize,
    rad: usize,
    versioner: bool,
) -> Result<Vec<Uppgift>, Text> {
    i_bakgrunden(&app, move |app| {
        Ok(app
            .visat(versioner)?
            .uppgifter(par, rad, app.exiftool.as_ref()))
    })
    .await
}

/// Vad som skiljer mellan bilderna på en rad, i ord.
#[tauri::command]
pub async fn beskriv_skillnad(
    app: Tillstand<'_>,
    par: usize,
    rad: usize,
    versioner: bool,
) -> Result<Beskrivning, Text> {
    i_bakgrunden(&app, move |app| {
        let svar = app.visat(versioner)?;
        let beskrivning = svar.beskriv(par, rad, app.exiftool.as_ref())?;
        Ok(match versioner {
            true => beskrivning.av_versioner(),
            false => beskrivning,
        })
    })
    .await
}

#[tauri::command]
pub async fn visa_i_utforskaren(
    app: Tillstand<'_>,
    plats: Filplats,
    versioner: bool,
) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        app.visat(versioner)?.visa_i_utforskaren(plats)
    })
    .await
}

/// Sparar en rapport i `mapp` och ger filens sökväg.
#[tauri::command]
pub async fn exportera(
    app: Tillstand<'_>,
    mapp: String,
    format: Filformat,
    sprak: Sprak,
) -> Result<String, Text> {
    i_bakgrunden(&app, move |app| {
        rapport::exportera(&*app.svar()?, &mapp, format, sprak).map(|fil| fil.display().to_string())
    })
    .await
}

/// Språket i fönstret. Notiserna kan visas när fönstret är stängt.
#[tauri::command]
pub async fn valj_sprak(app: Tillstand<'_>, sprak: Sprak) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        let nytt = sprak.valj("sv", "en");
        if app.lager.text(notis::SPRAK)? == nytt {
            return Ok(());
        }
        app.lager.skriv_text(notis::SPRAK, nytt)
    })
    .await
}
