//! Filter för skräpfiler. Dolda filer räknas alltid.

/// Mönster som döljs om användaren inte väljer något annat.
pub const STANDARD: &[&str] = &[
    "._*",
    ".DS_Store",
    ".Spotlight-V100",
    ".Trashes",
    ".fseventsd",
    ".TemporaryItems",
    ".DocumentRevisions-V100",
    "Thumbs.db",
    "desktop.ini",
    "*.db",
    "*.db-shm",
    "*.db-wal",
    "@eaDir",
    "#recycle",
    "System Volume Information",
    "$RECYCLE.BIN",
];

/// Papperskorgen: hit flyttas filer som ersätts, ångras eller väljs bort.
/// Namnet följer språket i datorn när en ny papperskorg skapas.
pub const PAPPERSKORG: &str = "Pixynk papperskorg";
/// Papperskorgens namn när datorn inte visas på svenska.
pub const TRASHBIN: &str = "Pixynk trashbin";
/// Papperskorgens namn före version 1.0, när appen hette Bildsynk.
pub const BILDSYNK_KORG: &str = "Bildsynk papperskorg";
/// Alla namn som en papperskorg kan ha. En befintlig används i den här
/// ordningen, så att filerna hamnar där de äldre redan ligger.
pub const KORGNAMN: [&str; 3] = [PAPPERSKORG, TRASHBIN, BILDSYNK_KORG];

/// Namnet på en ny papperskorg.
pub fn ny_papperskorg() -> &'static str {
    if crate::system::pa_svenska() {
        PAPPERSKORG
    } else {
        TRASHBIN
    }
}

/// Om namnet är en papperskorg eller undanlagda filer från appen.
pub fn ar_korg(namn: &str) -> bool {
    KORGNAMN.contains(&namn) || namn == UNDANLAGT
}

/// Hit flyttades filer som ersattes före version 0.11.0.
pub const UNDANLAGT: &str = "Bildsynk undanlagt";

/// Papperskorgar och undanlagda filer visas aldrig, oavsett filter,
/// och används aldrig till kopiering.
const ALLTID: [&str; 5] = ["#recycle", UNDANLAGT, PAPPERSKORG, TRASHBIN, BILDSYNK_KORG];

/// `nyckel` är i gemener.
pub fn alltid_dold(nyckel: &str) -> bool {
    ALLTID.iter().any(|namn| namn.to_lowercase() == nyckel)
}

/// Döljer filer och mappar vars namn stämmer med ett mönster.
/// `*` står för valfri text och `?` för ett tecken.
#[derive(Clone, Debug)]
pub struct Filter {
    /// Mönstret som det skrevs, och i gemener.
    monster: Vec<(String, Vec<char>)>,
}

impl Default for Filter {
    fn default() -> Self {
        Self::ny(STANDARD.iter().copied())
    }
}

impl Filter {
    pub fn ny<'a>(monster: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            monster: monster
                .into_iter()
                .chain(ALLTID)
                .map(|m| (m.to_owned(), m.to_lowercase().chars().collect()))
                .collect(),
        }
    }

    /// Ger det första mönstret som döljer namnet. `nyckel` är i gemener.
    pub fn doljer(&self, nyckel: &str) -> Option<&str> {
        let namn: Vec<char> = nyckel.chars().collect();
        self.monster
            .iter()
            .find(|(_, monster)| stammer(monster, &namn))
            .map(|(skrivet, _)| skrivet.as_str())
    }
}

fn stammer(monster: &[char], namn: &[char]) -> bool {
    let (mut m, mut n) = (0, 0);
    let mut stjarna: Option<(usize, usize)> = None;
    while n < namn.len() {
        if monster.get(m) == Some(&'*') {
            stjarna = Some((m, n));
            m += 1;
        } else if monster.get(m).is_some_and(|&t| t == '?' || t == namn[n]) {
            m += 1;
            n += 1;
        } else if let Some((sm, sn)) = stjarna {
            // Låt stjärnan omfatta ett tecken till och försök igen.
            stjarna = Some((sm, sn + 1));
            m = sm + 1;
            n = sn + 1;
        } else {
            return false;
        }
    }
    monster[m..].iter().all(|&t| t == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standardfiltret_doljer_skrap() {
        let filter = Filter::default();
        for (namn, monster) in [
            ("._bild.jpg", "._*"),
            (".ds_store", ".DS_Store"),
            ("thumbs.db", "Thumbs.db"),
            ("katalog.db", "*.db"),
            ("katalog.db-wal", "*.db-wal"),
            ("$recycle.bin", "$RECYCLE.BIN"),
        ] {
            assert_eq!(filter.doljer(namn), Some(monster), "{namn}");
        }
    }

    #[test]
    fn redigeringar_och_bilder_doljs_aldrig() {
        let filter = Filter::default();
        for namn in [
            "bild.xmp",
            "bild.thm",
            "bild.xml",
            "[originals]",
            "bild.jpg",
            "_.jpg",
            "x.db.jpg",
        ] {
            assert_eq!(filter.doljer(namn), None, "{namn}");
        }
    }

    #[test]
    fn nagra_namn_doljs_alltid() {
        let filter = Filter::ny([]);
        assert_eq!(filter.doljer("#recycle"), Some("#recycle"));
        assert_eq!(filter.doljer("bildsynk undanlagt"), Some(UNDANLAGT));
        assert_eq!(filter.doljer("bildsynk papperskorg"), Some(BILDSYNK_KORG));
        assert_eq!(filter.doljer("pixynk papperskorg"), Some(PAPPERSKORG));
        assert_eq!(filter.doljer("pixynk trashbin"), Some(TRASHBIN));
        assert!(KORGNAMN.contains(&ny_papperskorg()));
        assert!(alltid_dold("#recycle") && !alltid_dold("recycle"));
    }

    #[test]
    fn jokertecken() {
        let filter = Filter::ny(["a*b?c"]);
        assert!(filter.doljer("axxbbyc").is_some());
        assert!(filter.doljer("abc").is_none());
    }
}
