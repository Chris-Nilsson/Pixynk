//! Rapporterna över hela körningar. Kopieringen och papperskorgen har var sin
//! rapport, och här står vilka som hör ihop, och vad som inte syns i dem.

use serde::{de::DeserializeOwned, Deserialize, Serialize};

use karna::text::Text;

use crate::lager::Lager;
use crate::schema::{Korning, Parfiler};

const LISTAN: &str = "korningar.json";
/// Äldre körningar syns fortfarande som en rapport per kopiering.
const MAX: usize = 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Korningspost {
    pub id: String,
    /// Schemats namn. Saknas för en vanlig kopiering som har varit pausad.
    pub schema: Option<String>,
    pub profil: String,
    pub korning: Korning,
}

fn las_json<T: DeserializeOwned + Default>(lager: &Lager, namn: &str) -> T {
    // En skadad fil gör bara att körningarna visas var för sig.
    (lager.text(namn).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn skriv_json(lager: &Lager, namn: &str, vad: &impl Serialize) -> Result<(), Text> {
    let text = serde_json::to_string(vad).map_err(|e| Text::lika(&e.to_string()))?;
    lager.skriv_text(namn, &text)
}

fn detaljer(id: &str) -> String {
    format!("korning-{id}.json")
}

/// Den senaste först.
pub fn lista(lager: &Lager) -> Vec<Korningspost> {
    las_json(lager, LISTAN)
}

fn finns_inte() -> Text {
    Text::ny("Rapporten finns inte", "The report does not exist")
}

pub fn las(lager: &Lager, id: &str) -> Result<(Korningspost, Vec<Parfiler>), Text> {
    let post = lista(lager).into_iter().find(|post| post.id == id);
    let post = post.ok_or_else(finns_inte)?;
    let filer = las_json(lager, &detaljer(&post.id));
    Ok((post, filer))
}

/// Sparar en körning. Har den varit pausad ersätter den det som fanns, men det
/// som hände före pausen följer med.
pub fn spara(lager: &Lager, post: Korningspost, mut filer: Vec<Parfiler>) -> Result<(), Text> {
    let mut alla = lista(lager);
    if alla.iter().any(|fore| fore.id == post.id) {
        let fore: Vec<Parfiler> = las_json(lager, &detaljer(&post.id));
        for fore in fore {
            if let Some(par) = filer.iter_mut().find(|par| par.mappar == fore.mappar) {
                par.borttagna.splice(0..0, fore.borttagna);
                par.verifierade.splice(0..0, fore.verifierade);
            }
        }
        alla.retain(|fore| fore.id != post.id);
    }
    skriv_json(lager, &detaljer(&post.id), &filer)?;
    alla.insert(0, post);
    alla.truncate(MAX);
    skriv_json(lager, LISTAN, &alla)
}

/// Körningen är inte pausad längre, eftersom användaren stoppade den.
pub fn avsluta(lager: &Lager, id: &str, korning: &Korning) -> Result<(), Text> {
    let mut alla = lista(lager);
    let Some(post) = alla.iter_mut().find(|post| post.id == id) else {
        return Ok(());
    };
    post.korning = korning.clone();
    skriv_json(lager, LISTAN, &alla)
}
