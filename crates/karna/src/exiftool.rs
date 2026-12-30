//! Läser RAW-bilder med ExifTool. Enda filen som får starta ett program.
//!
//! ExifTool kan även ändra filer. Därför får det aldrig veta var en bild
//! ligger: appen läser filen själv och skickar bara innehållet. Argumenten är
//! fasta och innehåller aldrig en sökväg.

#![allow(clippy::disallowed_methods)]

use std::io::{self, Read, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::bild::{Radata, Radatafel, Radatalasare};
use crate::inspect::{summa_av_text, Innehallsfel};
use crate::kalla::Lasfel;
use crate::skriv;
use crate::text::Text;

#[cfg(windows)]
const UTAN_FONSTER: u32 = 0x0800_0000;

/// SHA-256 för ingenting alls: ExifTool hittade ingen bilddata.
const TOM: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

#[cfg(windows)]
const PROGRAM: &str = "exiftool.exe";
/// På Mac är ExifTool ett skript, som körs med den Perl som ingår i macOS.
#[cfg(target_os = "macos")]
const PROGRAM: &str = "exiftool";
#[cfg(target_os = "macos")]
const PERL: &str = "/usr/bin/perl";

type Argument = &'static [&'static str];

const UPPGIFTER: Argument = &[
    // Måste stå först. Hindrar ExifTool från att köra användarens egen
    // inställningsfil, som kan innehålla kod.
    "-config",
    "",
    "-s3",
    "-f",
    "-api",
    "ImageHashType=SHA256",
    "-DateTimeOriginal",
    "-Model",
    "-ImageWidth",
    "-ImageHeight",
    "-ImageDataHash",
    // Bilden kommer från appen, inte från en fil.
    "-",
];

/// Bilderna som kameran har lagt i RAW-filen, den största först.
const BILDER: Argument = &[
    "-config",
    "",
    "-b",
    "-JpgFromRaw",
    "-PreviewImage",
    "-PhotoshopThumbnail",
    "-ThumbnailImage",
    "-",
];

/// Uppgifter som kan förklara varför två versioner av en bild skiljer, som JSON.
const BESKRIVNING: Argument = &[
    "-config",
    "",
    "-j",
    "-G0",
    "-c",
    "%.5f",
    "-Software",
    "-XMP:CreatorTool",
    "-EXIF:ModifyDate",
    "-XMP:ModifyDate",
    "-XMP:MetadataDate",
    "-XMP:HistoryAction",
    "-XMP:HistorySoftwareAgent",
    "-XMP:HistoryWhen",
    "-Rating",
    "-Label",
    "-XMP:Subject",
    "-IPTC:Keywords",
    "-Title",
    "-Description",
    "-Caption-Abstract",
    "-ImageDescription",
    "-BitsPerSample",
    "-ICC_Profile:ProfileDescription",
    "-EXIF:ColorSpace",
    "-IFD0:Compression",
    "-GPSPosition",
    "-Copyright",
    "-LensModel",
    "-LensID",
    "-ExposureTime",
    "-FNumber",
    "-ISO",
    "-FocalLength",
    "-",
];

/// Skyddar mot en trasig fil som ger orimligt mycket data.
const MAX_SVAR: u64 = 200 << 20;

pub struct Exiftool {
    program: PathBuf,
}

impl Exiftool {
    /// `mapp` innehåller ExifTool och följer med appen.
    pub fn i(mapp: &Path) -> Option<Self> {
        let program = mapp.join(PROGRAM);
        program.is_file().then_some(Self { program })
    }

    fn starta(&self, argument: Argument) -> io::Result<Child> {
        #[cfg(windows)]
        let (program, skript) = (&self.program, None::<&Path>);
        #[cfg(target_os = "macos")]
        let (program, skript) = (Path::new(PERL), Some(&self.program));
        let mut kommando = Command::new(program);
        kommando
            .args(skript)
            .args(argument)
            // Miljön kan annars styra vilken kod som körs.
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        kommando.creation_flags(UTAN_FONSTER);
        if let Some(mapp) = self.program.parent() {
            kommando.current_dir(mapp);
        }
        for namn in ["SystemRoot", "TEMP", "TMP"] {
            if let Some(varde) = std::env::var_os(namn) {
                kommando.env(namn, varde);
            }
        }
        kommando.spawn()
    }

    /// Skickar filen till ExifTool och ger det som programmet skriver ut.
    fn kor(
        &self,
        argument: Argument,
        fil: &mut dyn Read,
        fortsatt: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, Radatafel> {
        let mut korning = Korning(self.starta(argument).map_err(programfel)?);
        let (Some(in_), Some(ut)) = (korning.0.stdin.take(), korning.0.stdout.take()) else {
            return Err(Radatafel::Program(Lasfel::ny(
                "ExifTool svarar inte",
                "ExifTool is not responding",
            )));
        };
        std::thread::scope(|trad| {
            // Svaret läses samtidigt. Annars kan båda programmen vänta på
            // varandra när svaret är stort.
            let svar = trad.spawn(|| {
                let mut svar = Vec::new();
                ut.take(MAX_SVAR).read_to_end(&mut svar).map(|_| svar)
            });
            let skickat = skicka(fil, in_, fortsatt);
            if skickat.is_err() {
                let _ = korning.0.kill();
            }
            let svar = svar.join();
            skickat?;
            svar.unwrap_or_else(|_| Err(io::Error::other("läsningen avbröts")))
                .map_err(programfel)
        })
    }
}

fn skicka(
    fil: &mut dyn Read,
    mut till: impl Write,
    fortsatt: &dyn Fn() -> bool,
) -> Result<(), Radatafel> {
    let mut buffert = vec![0; 1 << 20];
    loop {
        if !fortsatt() {
            return Err(Radatafel::Innehall(Innehallsfel::Avbruten));
        }
        let antal = match fil.read(&mut buffert) {
            Ok(0) => return Ok(()),
            Ok(antal) => antal,
            Err(fel) if fel.kind() == io::ErrorKind::Interrupted => continue,
            Err(fel) => return Err(Radatafel::Innehall(fel.into())),
        };
        // ExifTool får sluta läsa när det har fått det som behövs.
        if till.write_all(&buffert[..antal]).is_err() {
            return Ok(());
        }
    }
}

/// Stoppar programmet om något avbryter läsningen.
struct Korning(Child);

impl Drop for Korning {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Radatalasare for Exiftool {
    fn las(&self, fil: &mut dyn Read, fortsatt: &dyn Fn() -> bool) -> Result<Radata, Radatafel> {
        let svar = self.kor(UPPGIFTER, fil, fortsatt)?;
        tolka(&String::from_utf8_lossy(&svar)).ok_or_else(|| {
            Radatafel::Program(Lasfel::ny(
                "ExifTool gav inget svar",
                "ExifTool gave no answer",
            ))
        })
    }
}

impl Exiftool {
    /// Bilden som kameran har lagt i en RAW-fil. Tomt om den saknas. Efter
    /// den största bilden kan mindre följa, och de ska inte visas.
    pub fn inbaddad_bild(&self, fil: &mut dyn Read) -> Result<Vec<u8>, Radatafel> {
        self.kor(BILDER, fil, &|| true)
    }

    /// Program, redigeringar, färgprofil och annat som JSON.
    pub fn beskrivning(&self, fil: &mut dyn Read) -> Result<Vec<u8>, Radatafel> {
        self.kor(BESKRIVNING, fil, &|| true)
    }
}

fn programfel(fel: io::Error) -> Radatafel {
    Radatafel::Program(Lasfel(Text::av(|s| {
        skriv!(
            s,
            "ExifTool kunde inte köras: {fel}",
            "ExifTool could not be run: {fel}"
        )
    })))
}

/// En rad per uppgift, i samma ordning som i `UPPGIFTER`. Saknade är `-`.
fn tolka(svar: &str) -> Option<Radata> {
    let rader: Vec<Option<&str>> = svar
        .lines()
        .map(|rad| Some(rad.trim()).filter(|rad| *rad != "-"))
        .collect();
    let [fotodatum, kamera, bredd, hojd, summa] = rader[..] else {
        return None;
    };
    let tal = |text: Option<&str>| text?.parse().ok();
    Some(Radata {
        bilddata: summa.filter(|s| *s != TOM).and_then(summa_av_text),
        fotodatum: fotodatum.map(str::to_owned),
        kamera: kamera.map(str::to_owned),
        matt: tal(bredd).zip(tal(hojd)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svaret_tolkas_rad_for_rad() {
        let summa = "ab".repeat(32);
        let r = tolka(&format!(
            "2003:11:10 17:39:26\r\n-\r\n30\r\n20\r\n{summa}\r\n"
        ))
        .unwrap();
        assert_eq!(r.bilddata, Some([0xAB; 32]));
        assert_eq!(r.fotodatum.as_deref(), Some("2003:11:10 17:39:26"));
        assert_eq!((r.kamera, r.matt), (None, Some((30, 20))));
    }

    #[test]
    fn ingen_bilddata_ger_ingen_summa() {
        let r = tolka(&format!("-\n-\n-\n-\n{TOM}\n")).unwrap();
        assert_eq!(r, Radata::default());
        assert_eq!(tolka("-\n-\n-\n-\n-\n"), Some(Radata::default()));
        assert_eq!(tolka(""), None);
    }
}
