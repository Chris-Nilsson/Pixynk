//! Fönstrets kommandon för att verifiera filer. Arbetet görs i `tjanst`, som
//! bara läser i mapparna.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use karna::text::Text;
use karna::volym::enheter;
use tauri::State;
use tjanst::profil::Profil;
use tjanst::verifiering::{self, Lage, Resultat, Styrning, Tidigare};

use crate::kommandon::{i_bakgrunden, Tillstand};

#[derive(Default)]
pub struct Verifiering {
    /// Finns medan en verifiering pågår.
    pagar: Mutex<Option<Arc<Styrning>>>,
    /// Det senaste resultatet, som fönstret kan godkänna filer i.
    svar: Mutex<Option<Arc<Resultat>>>,
}

impl Verifiering {
    fn pagar(&self) -> MutexGuard<'_, Option<Arc<Styrning>>> {
        self.pagar.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn senaste(&self) -> MutexGuard<'_, Option<Arc<Resultat>>> {
        self.svar.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn svar(&self) -> Result<Arc<Resultat>, Text> {
        self.senaste().clone().ok_or_else(|| {
            Text::ny(
                "Det finns inget resultat. Verifiera igen.",
                "There is no result. Verify again.",
            )
        })
    }
}

type Verifieringen<'a> = State<'a, Verifiering>;

/// Vad som är sparat från tidigare verifieringar av ett par.
#[tauri::command]
pub async fn verifierat(app: Tillstand<'_>, profil: Profil, par: usize) -> Result<Tidigare, Text> {
    i_bakgrunden(&app, move |app| {
        verifiering::tidigare(&profil, par, &enheter(), &app.lager)
    })
    .await
}

/// Verifierar ett par. Tomt svar betyder att användaren avbröt.
#[tauri::command]
pub async fn verifiera(
    app: Tillstand<'_>,
    verifieringen: Verifieringen<'_>,
    profil: Profil,
    par: usize,
    borja_om: bool,
) -> Result<Option<Arc<Resultat>>, Text> {
    let styrning = Arc::new(Styrning::default());
    {
        let mut pagar = verifieringen.pagar();
        if pagar.is_some() {
            return Err(Text::ny(
                "En verifiering pågår redan",
                "A verification is already running",
            ));
        }
        *pagar = Some(Arc::clone(&styrning));
    }
    *verifieringen.senaste() = None;
    let svar = i_bakgrunden(&app, move |app| {
        verifiering::verifiera(&profil, par, &enheter(), &app.lager, borja_om, &styrning)
    })
    .await;
    *verifieringen.pagar() = None;
    let svar = svar?.map(Arc::new);
    verifieringen.senaste().clone_from(&svar);
    Ok(svar)
}

#[tauri::command]
pub fn verifieringslage(verifieringen: Verifieringen<'_>) -> Option<Lage> {
    (verifieringen.pagar().as_ref()).map(|styrning| styrning.lage())
}

#[tauri::command]
pub fn avbryt_verifiering(verifieringen: Verifieringen<'_>) {
    if let Some(styrning) = verifieringen.pagar().as_ref() {
        styrning.avbryt();
    }
}

#[tauri::command]
pub async fn godkann_fynd(
    app: Tillstand<'_>,
    verifieringen: Verifieringen<'_>,
    nr: usize,
) -> Result<(), Text> {
    let svar = verifieringen.svar()?;
    i_bakgrunden(&app, move |app| svar.godkann(&app.lager, nr)).await
}

/// `b` är målets fil i stället för källans.
#[tauri::command]
pub async fn visa_fynd(
    app: Tillstand<'_>,
    verifieringen: Verifieringen<'_>,
    nr: usize,
    b: bool,
) -> Result<(), Text> {
    let svar = verifieringen.svar()?;
    i_bakgrunden(&app, move |_| svar.visa_i_utforskaren(nr, b)).await
}
