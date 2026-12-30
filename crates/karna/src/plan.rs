//! Planen: vad användaren har valt att kopiera.
//!
//! Jämförelsen gör planen och kopieringen utför den. Här finns bara
//! uppgifterna, inget som ändrar en fil.

use std::path::MAIN_SEPARATOR;

use serde::{Deserialize, Serialize};

use crate::text::Text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub kalla: Rot,
    pub mal: Rot,
    pub poster: Vec<Planpost>,
}

/// En av de jämförda mapparna.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rot {
    pub sokvag: String,
    /// Diskens serienummer, så att en annan disk med samma bokstav märks.
    pub volym: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Till {
    Malet,
    Kallan,
}

impl Till {
    pub fn andra(self) -> Self {
        match self {
            Self::Malet => Self::Kallan,
            Self::Kallan => Self::Malet,
        }
    }
}

/// En fil som ska kopieras till samma plats på andra sidan, eller en mapp utan
/// filer som ska skapas där.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Planpost {
    /// Sökvägen räknat från den jämförda mappen, med `\` mellan delarna i
    /// Windows och `/` på Mac.
    pub sokvag: String,
    pub till: Till,
    /// Filen som kopieras, som den såg ut i jämförelsen.
    pub fil: Filuppgift,
    /// Filen som ersätts. Saknas när platsen var tom.
    pub ersatter: Option<Filuppgift>,
    pub mapp: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filuppgift {
    pub storlek: u64,
    /// Ändringstiden i Windows format, som i `kalla::Tid`.
    pub andrad: u64,
}

/// Namnet på filen som blir till, om det här är en halvfärdig kopia från rclone:
/// `bild.jpg.1a2b3c4d.partial`.
pub fn halvfardig(namn: &str) -> Option<&str> {
    let (fil, nummer) = namn.strip_suffix(".partial")?.rsplit_once('.')?;
    let ar_nummer = !fil.is_empty()
        && (1..=8).contains(&nummer.len())
        && nummer.bytes().all(|tecken| tecken.is_ascii_hexdigit());
    ar_nummer.then_some(fil)
}

/// Tecknet som skiljer mappar åt i det andra systemet. Det nekas i ett namn.
const FEL_SKILJE: char = if cfg!(windows) { '/' } else { '\\' };

/// Bara vanliga namn. Rclone skriver om vissa ovanliga tecken, och då skulle
/// fel fil kunna kopieras. Hellre stopp än en gissning.
pub fn kontrollera_namn(sokvag: &str) -> Result<(), Text> {
    let tecken_ok = |t: char| {
        !(t.is_control()
            || t == FEL_SKILJE
            || r#":*?"<>|‛"#.contains(t)
            || ('\u{2400}'..='\u{243F}').contains(&t)
            || ('\u{FF00}'..='\u{FFEF}').contains(&t)
            || t == char::REPLACEMENT_CHARACTER)
    };
    let del_ok =
        |del: &str| !del.is_empty() && !del.ends_with(['.', ' ']) && del.chars().all(tecken_ok);
    if sokvag.split(MAIN_SEPARATOR).all(del_ok) {
        Ok(())
    } else {
        Err(Text::ny(
            "Namnet innehåller tecken som inte kan kopieras säkert",
            "The name contains characters that cannot be copied safely",
        ))
    }
}
