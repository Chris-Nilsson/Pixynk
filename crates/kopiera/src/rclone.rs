//! Startar rclone. Enda filen i programmet som får starta något.
//!
//! Rclone kan även radera och spegla. Därför är kommandot fast: bara `copy`,
//! och alltid med en mapp dit ersatta filer flyttas. `verktyg/
//! kontrollera_skrivskydd.py` vaktar att inget annat läggs till.

#![allow(clippy::disallowed_methods)]

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use karna::inspect::{filsumma, summa_som_text};
use karna::skriv;
use karna::text::Text;
use serde_json::Value;

#[cfg(windows)]
const UTAN_FONSTER: u32 = 0x0800_0000;

#[cfg(windows)]
const PROGRAM: &str = "rclone.exe";
#[cfg(target_os = "macos")]
const PROGRAM: &str = "rclone";

/// SHA-256 för rclone 1.76.1. Något annat program startas aldrig.
#[cfg(target_os = "macos")]
const SUMMA: &str = "51a57a38e5f45fab1ab3e0b90f97674b3d66180719bc89018ace9b99d78761f5";
#[cfg(windows)]
const SUMMA: &str = "a85e45ea173c71fba29698c784a2af6173a3baafc522e67b409c3de6c4ad80c7";

const FASTA: &[&str] = &[
    // Bara filerna som skickas in, tecken för tecken.
    "--files-from-raw",
    "-",
    // Annars hoppas en fil med samma storlek och tid över, även om
    // innehållet skiljer.
    "--ignore-times",
    // Ingen inställningsfil läses.
    "--config=",
    "--use-json-log",
    "--log-level=INFO",
    "--stats=500ms",
    // Ett nytt försök skulle kunna flytta undan den nya filen.
    "--retries=1",
    // En fil i taget, så att ett avbrott berör högst en.
    "--transfers=1",
    "--no-update-dir-modtime",
    // Annars delar kopian plats på disken med originalet, och är ingen egen
    // kopia. Det gäller bara Mac.
    #[cfg(not(windows))]
    "--local-no-clone",
];

pub struct Rclone {
    program: PathBuf,
}

/// Kopiering åt ett håll.
pub(crate) struct Jobb<'a> {
    pub fran: PathBuf,
    pub till: PathBuf,
    /// Dit ersatta filer flyttas.
    pub undan: PathBuf,
    /// Med `/` mellan delarna, som rclone vill ha dem.
    pub filer: &'a BTreeSet<String>,
    /// Om mapparna fortfarande svarar. Frågas när en fil har misslyckats, så
    /// att resten inte försöks när nätverket är borta.
    pub svarar: &'a dyn Fn() -> bool,
}

/// Vad rclone säger att det gjorde, eller skulle ha gjort.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Svar {
    pub kopierade: BTreeSet<String>,
    pub undanlagda: BTreeSet<String>,
    pub fel: Vec<String>,
    pub avbruten: bool,
}

/// Vad rclone berättar medan det arbetar. Filerna har `/` mellan delarna.
#[derive(Debug)]
pub(crate) enum Besked<'a> {
    /// Kopierade byte sammanlagt, och filen som kopieras med byte av den.
    Lage {
        byte: u64,
        fil: Option<(&'a str, u64)>,
    },
    Kopierad(&'a str),
    Fel(&'a str),
}

/// Stoppar programmet om något avbryter.
struct Korning(Child);

impl Drop for Korning {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Rclone {
    /// `mapp` innehåller rclone och följer med programmet.
    pub fn i(mapp: &Path) -> Result<Self, Text> {
        let program = mapp.join(PROGRAM);
        let fil = std::fs::File::open(&program)
            .map_err(|_| Text::ny("Rclone saknas", "Rclone is missing"))?;
        match filsumma(fil, &|| true) {
            Ok(summa) if summa_som_text(&summa) == SUMMA => Ok(Self { program }),
            _ => Err(Text::ny(
                "Rclone är inte den version som programmet är byggt för",
                "Rclone is not the version this program was built for",
            )),
        }
    }

    /// `fortsatt` svarar nej för att avbryta.
    pub(crate) fn kor(
        &self,
        jobb: &Jobb,
        prov: bool,
        fortsatt: &dyn Fn(Besked) -> bool,
    ) -> Result<Svar, Text> {
        let mut kommando = Command::new(&self.program);
        kommando
            .arg("copy")
            .arg(&jobb.fran)
            .arg(&jobb.till)
            .arg("--backup-dir")
            .arg(&jobb.undan)
            .args(FASTA)
            // Miljön kan annars ändra vad rclone gör.
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut kommando, UTAN_FONSTER);
        if prov {
            kommando.arg("--dry-run");
        }
        for namn in ["SystemRoot", "TEMP", "TMP", "TMPDIR"] {
            if let Some(varde) = std::env::var_os(namn) {
                kommando.env(namn, varde);
            }
        }
        let mut korning = Korning(kommando.spawn().map_err(startfel)?);
        let (Some(mut in_), Some(ut)) = (korning.0.stdin.take(), korning.0.stderr.take()) else {
            return Err(Text::ny("Rclone svarar inte", "Rclone is not responding"));
        };
        let mut lista = String::new();
        for fil in jobb.filer {
            lista.push_str(fil);
            lista.push('\n');
        }
        in_.write_all(lista.as_bytes()).map_err(startfel)?;
        drop(in_);

        let mut svar = Svar::default();
        for rad in BufReader::new(ut).lines() {
            let fel = svar.fel.len();
            if !svar.tolka(&rad.map_err(startfel)?, fortsatt) {
                svar.avbruten = true;
                let _ = korning.0.kill();
                break;
            }
            if svar.fel.len() > fel && !(jobb.svarar)() {
                svar.avbruten = true;
                let _ = korning.0.kill();
                break;
            }
        }
        let slut = korning.0.wait().map_err(startfel)?;
        if !slut.success() && !svar.avbruten && svar.fel.is_empty() {
            svar.fel.push(slut.to_string());
        }
        Ok(svar)
    }
}

impl Svar {
    /// Läser en rad ur loggen och berättar vad den säger.
    fn tolka(&mut self, rad: &str, fortsatt: &dyn Fn(Besked) -> bool) -> bool {
        let Ok(post) = serde_json::from_str::<Value>(rad) else {
            if !rad.trim().is_empty() {
                self.fel.push(rad.to_owned());
                return fortsatt(Besked::Fel(rad));
            }
            return true;
        };
        let text = |namn: &str| post[namn].as_str().unwrap_or_default();
        // macOS kan svara med å, ä och ö uppdelade. Jämförelsen använder
        // alltid hela tecken, se `karna::filnamn`.
        let objekt = karna::filnamn(text("object").into());
        let fil = objekt.to_str().unwrap_or_default();
        let handelse = text("msg");
        if !matches!(text("level"), "info" | "notice" | "debug") {
            let fel = if fil.is_empty() {
                handelse.to_owned()
            } else {
                format!("{fil}: {handelse}")
            };
            self.fel.push(fel.clone());
            return fortsatt(Besked::Fel(&fel));
        } else if text("skipped") == "copy" || handelse.starts_with("Copied") {
            self.kopierade.insert(fil.to_owned());
            return fortsatt(Besked::Kopierad(fil));
        } else if text("skipped") == "move" || handelse.starts_with("Moved") {
            self.undanlagda.insert(fil.to_owned());
        }
        let lage = &post["stats"];
        let Some(byte) = lage["bytes"].as_u64() else {
            return true;
        };
        let nu = &lage["transferring"][0];
        let fil = nu["name"].as_str().zip(nu["bytes"].as_u64());
        fortsatt(Besked::Lage { byte, fil })
    }
}

fn startfel(fel: std::io::Error) -> Text {
    Text::av(|s| {
        skriv!(
            s,
            "Rclone kunde inte köras: {fel}",
            "Rclone could not be run: {fel}"
        )
    })
}
