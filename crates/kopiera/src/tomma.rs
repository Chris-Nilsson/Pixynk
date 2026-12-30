//! Tar bort tomma mappar som är raderade på den andra sidan. Windows nekar om
//! något finns kvar i en mapp, även om det är dolt.

use std::path::Path;

use karna::plan::{kontrollera_namn, Rot, Till};

use crate::kontroll::{oppna_plan, Granser, Hinder, Villkor};
use crate::radera;

/// Mapparna anges med sidan de ligger på. Ger dem som togs bort. En mapp som
/// finns på den andra sidan, eller inte är tom, får vara kvar.
pub fn ta_bort_tomma(
    [kalla, mal]: [&Rot; 2],
    tomma: &[(Till, String)],
    granser: &Granser,
    villkor: &Villkor,
) -> Result<Vec<(Till, String)>, Vec<Hinder>> {
    let pa_sidan = |till| tomma.iter().any(|(sida, _)| *sida == till);
    let mappar = oppna_plan([kalla, mal], tomma.is_empty(), granser, villkor, pa_sidan)?;
    let mut tomma = tomma.to_vec();
    // Den innersta först.
    tomma.sort_by_key(|(_, mapp)| std::cmp::Reverse(Path::new(mapp).components().count()));
    tomma.dedup();
    tomma.retain(|(till, mapp)| {
        let plats = Path::new(mapp);
        let andra = mappar.sida(till.andra());
        kontrollera_namn(mapp).is_ok()
            && mappar.svarar()
            && andra.uppgift(plats) == Ok(None)
            && radera::tom_mapp(mappar.sida(*till), plats)
    });
    Ok(tomma)
}
