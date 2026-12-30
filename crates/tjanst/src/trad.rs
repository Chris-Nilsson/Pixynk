//! Mappträdet: undermapparna på båda sidor, en nivå i taget.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use karna::filter::Filter;
use karna::kalla::{namnnyckel, Kalla, Typ};
use karna::text::Text;
use serde::Serialize;

/// En undermapp. Mappar med samma nyckel på båda sidor blir en gren.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Gren {
    pub nyckel: String,
    pub namn: String,
    /// Sökvägar på sidan. Tomt om mappen saknas där, och flera om namnen bara
    /// skiljer i stora och små bokstäver.
    pub a: Vec<String>,
    pub b: Vec<String>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Grenar {
    pub mappar: Vec<Gren>,
    pub fel_a: Option<Text>,
    pub fel_b: Option<Text>,
}

/// Mapparna som ligger i mappen `nyckel`, som är tom för den översta nivån.
pub fn grenar(
    a: &dyn Kalla,
    b: &dyn Kalla,
    filter: &Filter,
    nyckel: &str,
    i_a: &[String],
    i_b: &[String],
) -> Grenar {
    let mut mappar = BTreeMap::new();
    let fel_a = las(a, filter, nyckel, i_a, &mut mappar, |gren| &mut gren.a);
    let fel_b = las(b, filter, nyckel, i_b, &mut mappar, |gren| &mut gren.b);
    Grenar {
        mappar: mappar.into_values().collect(),
        fel_a: fel_a.err(),
        fel_b: fel_b.err(),
    }
}

fn las(
    kalla: &dyn Kalla,
    filter: &Filter,
    ovanfor: &str,
    sokvagar: &[String],
    mappar: &mut BTreeMap<String, Gren>,
    sida: impl Fn(&mut Gren) -> &mut Vec<String>,
) -> Result<(), Text> {
    for sokvag in sokvagar {
        let sokvag = Path::new(sokvag);
        if !sokvag
            .components()
            .all(|d| matches!(d, Component::Normal(_)))
        {
            return Err(Text::ny("Ogiltig sökväg", "Invalid path"));
        }
        for post in kalla.lista(sokvag).map_err(|fel| fel.0)? {
            let namn = namnnyckel(&post.namn);
            if post.typ != Typ::Mapp || filter.doljer(&namn).is_some() {
                continue;
            }
            let nyckel = if ovanfor.is_empty() {
                namn
            } else {
                format!("{ovanfor}\\{namn}")
            };
            let gren = mappar.entry(nyckel.clone()).or_insert_with(|| Gren {
                nyckel,
                namn: post.namn.to_string_lossy().into_owned(),
                ..Gren::default()
            });
            // Ett namn med ogiltig Unicode går att kryssa ur men inte öppna.
            if let Some(hela) = sokvag.join(&post.namn).to_str() {
                sida(gren).push(hela.to_owned());
            }
        }
    }
    Ok(())
}
