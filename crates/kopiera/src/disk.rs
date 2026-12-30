//! Skiljer datorns egna diskar från nätverket.

use std::path::{Component, Path, Prefix};

use karna::text::Text;
use karna::volym::{enheter, Enhetstyp};

/// Om sökvägen går till en annan dator eller en NAS. Avgörs utan att något
/// öppnas. En plats som varken är en disk eller ett nätverk nekas.
pub fn pa_natverket(sokvag: &Path) -> Result<bool, Text> {
    let typ = match sokvag.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => return Ok(true),
            Prefix::Disk(bokstav) | Prefix::VerbatimDisk(bokstav) => {
                let bokstav = char::from(bokstav.to_ascii_uppercase());
                enheter().into_iter().find(|e| e.bokstav == bokstav)
            }
            _ => None,
        },
        _ => None,
    };
    match typ.map(|enhet| enhet.typ) {
        Some(Enhetstyp::Intern | Enhetstyp::Flyttbar) => Ok(false),
        Some(Enhetstyp::Natverk) => Ok(true),
        Some(Enhetstyp::Annan) | None => Err(Text::ny(
            "Mappen ligger varken på en disk i datorn eller på nätverket",
            "The folder is neither on a drive in this computer nor on the network",
        )),
    }
}
