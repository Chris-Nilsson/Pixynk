//! Välja mappar i appens egen lista. Windows egen mappruta används inte,
//! eftersom det går att radera och döpa om mappar i den.

use std::path::{Path, PathBuf, MAIN_SEPARATOR};

use karna::filter::Filter;
use karna::kalla::{namnnyckel, Diskkalla, Kalla, Lasfel, Typ};
use karna::skriv;
use karna::text::Text;
use karna::volym::{delningar, Enhet, Enhetstyp};
use serde::Serialize;

use crate::lager::Lager;
use crate::profil::Mapp;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Plats {
    pub namn: String,
    pub sokvag: String,
}

/// En mapp som visas i listan, med mapparna i den.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Visning {
    pub sokvag: String,
    /// Saknas när mappen ligger överst på en disk eller en delning.
    pub upp: Option<String>,
    pub mappar: Vec<Plats>,
}

/// En plats att börja leta på.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Genvag {
    pub namn: Text,
    pub sokvag: String,
}

/// Det som mappväljaren visar innan användaren har valt något.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Start {
    /// Disken med Windows, eller användarens hemmapp på Mac.
    pub sokvag: String,
    pub genvagar: Vec<Genvag>,
}

/// `egna` är användarens egna mappar, som skrivbordet. De visas först.
pub fn start(systemdisk: Option<String>, egna: &[(Text, PathBuf)], enheter: &[Enhet]) -> Start {
    let mut genvagar: Vec<_> = egna
        .iter()
        .map(|(namn, mapp)| Genvag {
            namn: namn.clone(),
            sokvag: mapp.display().to_string(),
        })
        .collect();
    genvagar.extend(enheter.iter().map(|enhet| {
        let typ = match enhet.typ {
            Enhetstyp::Intern => Text::ny("Lokal disk", "Local disk"),
            Enhetstyp::Flyttbar => Text::ny("Flyttbar disk", "Removable disk"),
            Enhetstyp::Natverk => Text::ny("Nätverksenhet", "Network drive"),
            Enhetstyp::Annan => Text::ny("Annan enhet", "Other drive"),
        };
        let namn = if enhet.namn.is_empty() {
            typ
        } else {
            Text::lika(&enhet.namn)
        };
        Genvag {
            namn: Text::av(|s| format!("{} ({})", namn.pa(s), enhet.disk())),
            sokvag: enhet.rot().display().to_string(),
        }
    }));
    let sokvag = systemdisk
        .and_then(|disk| tolka(&disk).ok())
        .or_else(|| Some(enheter.first()?.rot()))
        .unwrap_or_else(|| if cfg!(windows) { "C:\\" } else { "/" }.into());
    Start {
        sokvag: sokvag.display().to_string(),
        genvagar,
    }
}

pub fn visa(sokvag: &str) -> Result<Visning, Text> {
    if let Some(server) = server(sokvag) {
        return visa_server(server);
    }
    let sokvag = tolka(sokvag)?;
    let poster = Diskkalla::ny(&sokvag)
        .and_then(|kalla| kalla.lista(Path::new("")))
        .map_err(|fel| oppningsfel(&sokvag, &fel))?;
    let filter = Filter::default();
    let mut mappar: Vec<_> = poster
        .into_iter()
        .filter(|post| post.typ == Typ::Mapp)
        .map(|post| (namnnyckel(&post.namn), post.namn))
        .filter(|(nyckel, _)| filter.doljer(nyckel).is_none())
        .collect();
    mappar.sort();
    Ok(Visning {
        upp: ovanfor(&sokvag),
        mappar: mappar
            .into_iter()
            .map(|(_, namn)| Plats {
                sokvag: sokvag.join(&namn).display().to_string(),
                namn: namn.to_string_lossy().into_owned(),
            })
            .collect(),
        sokvag: sokvag.display().to_string(),
    })
}

/// Namnet på en NAS eller dator, om sökvägen bara är `\\\\namn`.
fn server(sokvag: &str) -> Option<&str> {
    // På Mac ansluts delningen i Finder och syns sedan bland diskarna.
    if !cfg!(windows) {
        return None;
    }
    let namn = sokvag.trim().trim_matches('"').strip_prefix(r"\\")?;
    let namn = namn.strip_suffix('\\').unwrap_or(namn);
    let tecken_ok = |t: char| t.is_alphanumeric() || "-_.".contains(t);
    (namn.chars().any(char::is_alphanumeric) && namn.chars().all(tecken_ok)).then_some(namn)
}

/// Mapparna som en NAS delar ut.
fn visa_server(server: &str) -> Result<Visning, Text> {
    let namn = delningar(server).map_err(|fel| {
        Text::av(|s| {
            skriv!(
                s,
                "{server} visar inte sina delade mappar. Kontrollera namnet, och öppna \\\\{server} \
                 i Utforskaren en gång om du behöver logga in. ({fel})",
                "{server} does not show its shared folders. Check the name, and open \\\\{server} \
                 in File Explorer once if you need to sign in. ({fel})"
            )
        })
    })?;
    let dold = Filter::default();
    Ok(Visning {
        sokvag: format!(r"\\{server}"),
        upp: None,
        mappar: namn
            .into_iter()
            .filter(|namn| dold.doljer(&namnnyckel(namn.as_ref())).is_none())
            .map(|namn| Plats {
                sokvag: format!(r"\\{server}\{namn}"),
                namn,
            })
            .collect(),
    })
}

/// Ovanför en delning finns listan med serverns alla delningar.
fn ovanfor(sokvag: &Path) -> Option<String> {
    if let Some(upp) = sokvag.parent() {
        return Some(upp.display().to_string());
    }
    let text = sokvag.to_str()?.strip_prefix(r"\\")?;
    let (namn, _) = text.split_once('\\')?;
    server(&format!(r"\\{namn}")).map(|namn| format!(r"\\{namn}"))
}

/// Kontrollerar att mappen går att läsa och får väljas.
pub fn valj(sokvag: &str, enheter: &[Enhet], lager: &Lager) -> Result<Mapp, Text> {
    if let Some(server) = server(sokvag) {
        return Err(Text::av(|s| {
            skriv!(
                s,
                "Välj en av de delade mapparna på {server}",
                "Select one of the shared folders on {server}"
            )
        }));
    }
    let sokvag = tolka(sokvag)?;
    let kalla = Diskkalla::ny(&sokvag)
        .and_then(|kalla| kalla.kontrollera_rot().map(|()| kalla))
        .map_err(|fel| oppningsfel(&sokvag, &fel))?;
    lager.kontrollera(&kalla)?;
    let sokvag = sokvag.display().to_string();
    Ok(Mapp {
        volym: disk(&sokvag).and_then(|disk| enhet(disk, enheter)?.volym),
        sokvag,
    })
}

/// Hittar mappen igen, även om disken har fått en ny bokstav. Ger också ett
/// meddelande om sökvägen har ändrats.
pub fn hitta(mapp: &Mapp, enheter: &[Enhet]) -> Result<(PathBuf, Option<Text>), Text> {
    let sokvag = tolka(&mapp.sokvag)?;
    let (Some(volym), Some(forut)) = (mapp.volym, disk(&mapp.sokvag)) else {
        return Ok((sokvag, None));
    };
    let nuvarande = enhet(forut, enheter);
    if nuvarande.is_some_and(|e| e.volym == Some(volym)) {
        return Ok((sokvag, None));
    }
    let samma: Vec<_> = enheter.iter().filter(|e| e.volym == Some(volym)).collect();
    match samma[..] {
        [ny] => {
            let rest = &mapp.sokvag[forut.len()..];
            let flyttad = ny.rot().join(rest.trim_start_matches(MAIN_SEPARATOR));
            let (nu, visas) = (ny.disk(), flyttad.display());
            let meddelande = Text::av(|s| {
                if cfg!(windows) {
                    skriv!(
                        s,
                        "Disken har bytt bokstav från {forut} till {nu}. {visas} används.",
                        "The drive letter has changed from {forut} to {nu}. {visas} is used."
                    )
                } else {
                    skriv!(
                        s,
                        "Disken har bytt plats från {forut} till {nu}. {visas} används.",
                        "The drive has moved from {forut} to {nu}. {visas} is used."
                    )
                }
            });
            Ok((flyttad, Some(meddelande)))
        }
        [] if nuvarande.is_some() => Err(Text::av(|s| {
            skriv!(
                s,
                "En annan disk än den som valdes finns nu på {forut}",
                "A different drive than the selected one is now at {forut}"
            )
        })),
        [] => Err(Text::av(|s| {
            skriv!(
                s,
                "Disken {forut} är inte ansluten",
                "Drive {forut} is not connected"
            )
        })),
        _ => Err(Text::av(|s| {
            skriv!(
                s,
                "Flera anslutna diskar har samma serienummer som {forut}. \
                 Koppla från den som inte ska jämföras.",
                "Several connected drives have the same serial number as {forut}. \
                 Disconnect the one that should not be compared."
            )
        })),
    }
}

/// Läser en sökväg som användaren har skrivit eller klistrat in.
fn tolka(text: &str) -> Result<PathBuf, Text> {
    let text = text.trim().trim_matches('"');
    #[cfg(windows)]
    let text = {
        let mut text = text.replace('/', "\\");
        // `D:` betyder annars den mapp som råkar vara aktuell på disken.
        if text.len() == 2 && text.ends_with(':') {
            text.push('\\');
        }
        text
    };
    let sokvag = PathBuf::from(text);
    if !sokvag.is_absolute() {
        return Err(if cfg!(windows) {
            Text::ny(
                "Skriv hela sökvägen, till exempel D:\\Bilder eller \\\\server\\delning",
                "Type the full path, for example D:\\Pictures or \\\\server\\share",
            )
        } else {
            Text::ny(
                "Skriv hela sökvägen, till exempel /Volumes/Foton/Bilder",
                "Type the full path, for example /Volumes/Photos/Pictures",
            )
        });
    }
    Ok(sokvag)
}

pub fn oppningsfel(sokvag: &Path, orsak: &Lasfel) -> Text {
    Text::av(|s| {
        skriv!(
            s,
            "{} kan inte öppnas: {}",
            "{} cannot be opened: {}",
            sokvag.display(),
            orsak.0.pa(s)
        )
    })
}

/// Disken i en sökväg, som `Enhet::disk` skriver den.
#[cfg(windows)]
fn disk(sokvag: &str) -> Option<&str> {
    let disk = sokvag.get(..2)?;
    (disk.ends_with(':') && disk.starts_with(|b: char| b.is_ascii_alphabetic())).then_some(disk)
}

/// Allt utanför /Volumes ligger på startdisken.
#[cfg(not(windows))]
fn disk(sokvag: &str) -> Option<&str> {
    let Some(rest) = sokvag.strip_prefix("/Volumes/") else {
        return sokvag.get(..1).filter(|rot| *rot == "/");
    };
    let namn = rest.split('/').next().unwrap_or_default();
    sokvag.get(.."/Volumes/".len() + namn.len())
}

fn enhet<'a>(disk: &str, enheter: &'a [Enhet]) -> Option<&'a Enhet> {
    enheter.iter().find(|e| e.disk().eq_ignore_ascii_case(disk))
}
