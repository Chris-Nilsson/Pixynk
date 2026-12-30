//! Skiljer datorns egna diskar från nätverket.

use std::path::Path;

use karna::text::Text;

/// Om sökvägen går till en annan dator eller en NAS. Avgörs utan att något
/// öppnas. En plats som varken är en disk eller ett nätverk nekas.
pub fn pa_natverket(sokvag: &Path) -> Result<bool, Text> {
    natverk(sokvag).ok_or_else(|| {
        Text::ny(
            "Mappen ligger varken på en disk i datorn eller på nätverket",
            "The folder is neither on a drive in this computer nor on the network",
        )
    })
}

#[cfg(windows)]
fn natverk(sokvag: &Path) -> Option<bool> {
    use karna::volym::{enheter, Enhetstyp};
    use std::path::{Component, Prefix};

    let Some(Component::Prefix(prefix)) = sokvag.components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => Some(true),
        Prefix::Disk(bokstav) | Prefix::VerbatimDisk(bokstav) => {
            let bokstav = char::from(bokstav.to_ascii_uppercase());
            let enhet = enheter().into_iter().find(|e| e.bokstav == bokstav)?;
            match enhet.typ {
                Enhetstyp::Intern | Enhetstyp::Flyttbar => Some(false),
                Enhetstyp::Natverk => Some(true),
                Enhetstyp::Annan => None,
            }
        }
        _ => None,
    }
}

#[cfg(not(windows))]
use karna::volym::pa_natverket as natverk;
