//! Bildinformation: fotodatum, kamera och mått.

use std::io::{BufReader, Read};
use std::path::Path;

use exif::{In, Tag, Value};

use crate::analys::Bildyta;
use crate::avkodning;
use crate::datum::Fotodatum;
use crate::exiftool::Exiftool;
use crate::inspect::{Innehallsfel, Summa};
use crate::kalla::{Diskkalla, Lasfel, Tid};
use crate::scan::Fil;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bildinfo {
    pub fotodatum: Fotodatum,
    pub kamera: Option<String>,
    pub matt: Option<(u32, u32)>,
}

const RAW: [&str; 27] = [
    "nef", "nrw", "raf", "crw", "cr2", "cr3", "arw", "srf", "sr2", "srw", "dng", "orf", "rw2",
    "raw", "rwl", "pef", "3fr", "fff", "erf", "kdc", "dcr", "mrw", "x3f", "iiq", "mef", "mos",
    "gpr",
];

/// Hur en fil kan undersökas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    /// RAW och andra bilder som ExifTool läser.
    Exiftool,
    Annat,
}

impl Format {
    pub fn av(fil: &Fil) -> Self {
        Self::av_sokvag(&fil.sokvag)
    }

    pub fn av_sokvag(sokvag: &Path) -> Self {
        let Some(andelse) = sokvag.extension().and_then(|a| a.to_str()) else {
            return Self::Annat;
        };
        match andelse.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "jpe" | "thm" => Self::Jpeg,
            "tif" | "tiff" | "png" | "heic" | "heif" | "hif" => Self::Exiftool,
            andelse if RAW.contains(&andelse) => Self::Exiftool,
            _ => Self::Annat,
        }
    }
}

/// Det som ett externt program läser ur en bild, utan att få veta var den ligger.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Radata {
    /// Kontrollsumma för bilddatan. Saknas om programmet inte hittade någon.
    pub bilddata: Option<Summa>,
    pub fotodatum: Option<String>,
    pub kamera: Option<String>,
    pub matt: Option<(u32, u32)>,
}

impl Radata {
    pub fn info(&self, nu: Tid) -> Bildinfo {
        Bildinfo {
            fotodatum: Fotodatum::tolka(self.fotodatum.as_deref(), nu),
            kamera: self.kamera.clone(),
            matt: self.matt,
        }
    }
}

/// Varför en bild inte gick att undersöka.
#[derive(Debug, PartialEq, Eq)]
pub enum Radatafel {
    /// Felet gäller filen eller jämförelsen.
    Innehall(Innehallsfel),
    /// Felet gäller programmet som läser bilden.
    Program(Lasfel),
}

pub trait Radatalasare: Sync {
    fn las(&self, fil: &mut dyn Read, fortsatt: &dyn Fn() -> bool) -> Result<Radata, Radatafel>;
}

/// Läser bildinformationen i början av en JPEG. En trasig del räknas som att
/// uppgiften saknas.
pub fn jpeginfo(fil: impl Read, nu: Tid) -> Result<Bildinfo, Lasfel> {
    let tom = Bildinfo {
        fotodatum: Fotodatum::Saknas,
        kamera: None,
        matt: None,
    };
    let data = match exif::get_exif_attr_from_jpeg(&mut BufReader::new(fil)) {
        Ok(data) => data,
        Err(exif::Error::Io(fel)) => return Err(fel.into()),
        Err(_) => return Ok(tom),
    };
    let mut lasare = exif::Reader::new();
    lasare.continue_on_error(true);
    let exif = match lasare.read_raw(data) {
        Ok(exif) => exif,
        Err(exif::Error::PartialResult(del)) => del.into_inner().0,
        Err(_) => return Ok(tom),
    };
    let text = |tagg| match &exif.get_field(tagg, In::PRIMARY)?.value {
        Value::Ascii(delar) => {
            let text = String::from_utf8_lossy(delar.first()?).into_owned();
            Some(text.trim_matches(['\0', ' ']).to_owned())
        }
        _ => None,
    };
    let tal = |tagg| exif.get_field(tagg, In::PRIMARY)?.value.get_uint(0);
    Ok(Bildinfo {
        fotodatum: Fotodatum::tolka(text(Tag::DateTimeOriginal).as_deref(), nu),
        kamera: text(Tag::Model).filter(|namn| !namn.is_empty()),
        matt: tal(Tag::PixelXDimension).zip(tal(Tag::PixelYDimension)),
    })
}

/// Större bilder än så här skickas inte till fönstret.
const MAX_BILD: u64 = 200 << 20;

/// Hur mycket av en film som genomsöks efter en färdig JPEG-bild.
const MAX_SOK: u64 = 16 << 20;

/// Hur en bild ur filen kan tas fram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Visning {
    /// Fönstret kan visa filen som den är.
    Fonster,
    /// Windows avkodar bilden, och annars letar ExifTool efter en inbäddad.
    Windows,
    /// ExifTool hämtar kamerans egen bild, och annars avkodar Windows.
    Raw,
    Film,
    Ingen,
}

impl Visning {
    fn av(sokvag: &Path) -> Self {
        let andelse = sokvag.extension().and_then(|a| a.to_str());
        match andelse.unwrap_or_default().to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "jpe" | "jfif" | "thm" | "png" | "gif" | "bmp" | "webp" | "avif" => {
                Self::Fonster
            }
            "tif" | "tiff" | "heic" | "heif" | "hif" | "jxr" | "wdp" | "hdp" | "jxl" | "ico"
            | "dds" | "psd" | "psb" => Self::Windows,
            "avi" | "mov" | "mp4" | "m4v" | "3gp" | "3g2" | "wmv" | "asf" | "mts" | "m2ts"
            | "mpg" | "mpeg" | "mkv" | "webm" => Self::Film,
            andelse if RAW.contains(&andelse) => Self::Raw,
            _ => Self::Ingen,
        }
    }
}

/// Om det är värt att försöka visa en bild ur filen.
pub fn kan_ha_bild(sokvag: &Path) -> bool {
    Visning::av(sokvag) != Visning::Ingen
}

/// Tar fram en bild som fönstret kan visa. Bilder som måste avkodas görs högst
/// `hojd` bildpunkter höga. `None` om det inte går att få fram någon.
pub fn visningsbild(
    kalla: &Diskkalla,
    fil: &Path,
    hojd: u32,
    exiftool: Option<&Exiftool>,
) -> Result<Option<Vec<u8>>, Lasfel> {
    let visning = Visning::av(fil);
    if visning == Visning::Ingen {
        return Ok(None);
    }
    let mut data = Vec::new();
    let mut lasare = kalla.oppna_fil(fil)?;
    (&mut lasare).take(16).read_to_end(&mut data)?;
    if gar_att_visa(&data) {
        lasare.take(MAX_BILD).read_to_end(&mut data)?;
        if data.len() as u64 > MAX_BILD {
            return Err(Lasfel::ny(
                "Bilden är för stor för att visas",
                "The picture is too large to show",
            ));
        }
        return Ok(Some(data));
    }
    let inbaddad = || match exiftool {
        Some(exiftool) => inbaddad(exiftool, kalla, fil),
        None => Ok(None),
    };
    let avkodad = || Ok(avkodning::bild(kalla.oppna_fil(fil)?, hojd));
    match visning {
        Visning::Raw => inbaddad()?.map_or_else(avkodad, |bild| Ok(Some(bild))),
        Visning::Film => match avkodning::film(kalla.oppna_fil(fil)?, hojd) {
            Some(bild) => Ok(Some(bild)),
            None => {
                let mut borjan = Vec::new();
                kalla
                    .oppna_fil(fil)?
                    .take(MAX_SOK)
                    .read_to_end(&mut borjan)?;
                Ok(hitta_jpeg(&borjan).map(<[u8]>::to_vec))
            }
        },
        _ => avkodad()?.map_or_else(inbaddad, |bild| Ok(Some(bild))),
    }
}

/// Så höga bilder jämförs punkt för punkt. Större förminskas.
const MAX_ANALYS: u32 = 8192;

/// Alla bildpunkter, omräknade till sRGB och rättvända. `None` om formatet
/// inte går att jämföra punkt för punkt, som RAW och film.
pub fn bildpunkter(kalla: &Diskkalla, fil: &Path) -> Result<Option<Bildyta>, Lasfel> {
    match Visning::av(fil) {
        Visning::Fonster | Visning::Windows => {
            let bmp = avkodning::bild(kalla.oppna_fil(fil)?, MAX_ANALYS);
            Ok(bmp.as_deref().and_then(ur_bmp))
        }
        _ => Ok(None),
    }
}

/// Läser en bild som `avkodning` har gjort: 24 bitar och översta raden först.
fn ur_bmp(bmp: &[u8]) -> Option<Bildyta> {
    let tal = |i: usize| Some(i32::from_le_bytes(bmp.get(i..i + 4)?.try_into().ok()?));
    let (bredd, hojd) = (tal(18)? as usize, tal(22)?.unsigned_abs() as usize);
    let mut punkter = Vec::with_capacity(bredd * hojd * 3);
    let rader = bmp.get(54..)?.chunks_exact((bredd * 3).next_multiple_of(4));
    for rad in rader.take(hojd) {
        for punkt in rad[..bredd * 3].as_chunks::<3>().0 {
            punkter.extend([punkt[2], punkt[1], punkt[0]]);
        }
    }
    (punkter.len() == bredd * hojd * 3).then_some(Bildyta {
        bredd,
        hojd,
        punkter,
    })
}

fn inbaddad(exiftool: &Exiftool, kalla: &Diskkalla, fil: &Path) -> Result<Option<Vec<u8>>, Lasfel> {
    let data = exiftool
        .inbaddad_bild(&mut kalla.oppna_fil(fil)?)
        .map_err(|fel| match fel {
            Radatafel::Program(fel) | Radatafel::Innehall(Innehallsfel::Las(fel)) => fel,
            Radatafel::Innehall(_) => {
                Lasfel::ny("Läsningen avbröts", "The reading was interrupted")
            }
        })?;
    Ok(Some(data).filter(|data| gar_att_visa(data)))
}

/// Format som webbläsaren i fönstret avkodar själv.
fn gar_att_visa(data: &[u8]) -> bool {
    let riff = data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP");
    let avif = data.get(4..12) == Some(b"ftypavif");
    riff || avif
        || [&b"\xFF\xD8\xFF"[..], b"\x89PNG", b"GIF8", b"BM"]
            .iter()
            .any(|borjan| data.starts_with(borjan))
}

/// Letar upp den första hela JPEG-bilden. Äldre kameror sparar film som en rad
/// JPEG-bilder.
fn hitta_jpeg(data: &[u8]) -> Option<&[u8]> {
    let mut fran = 0;
    loop {
        fran += data[fran..].windows(3).position(|b| b == b"\xFF\xD8\xFF")?;
        if let Some(langd) = jpeglangd(&data[fran..]) {
            return Some(&data[fran..fran + langd]);
        }
        fran += 2;
    }
}

/// Längden på bilden som `data` börjar med, om alla delar hänger ihop.
fn jpeglangd(data: &[u8]) -> Option<usize> {
    let mut vid = 2;
    let mut har_matt = false;
    loop {
        let &[0xFF, typ, hog, lag] = data.get(vid..vid + 4)? else {
            return None;
        };
        har_matt |= matches!(typ, 0xC0..=0xC2);
        if !matches!(typ, 0xC0..=0xCF | 0xDA..=0xFE) {
            return None;
        }
        vid += 2 + usize::from(u16::from_be_bytes([hog, lag]));
        if typ == 0xDA {
            let slut = data.get(vid..)?.windows(2).position(|b| b == b"\xFF\xD9")?;
            return har_matt.then_some(vid + slut + 2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_hittas_i_en_film() {
        let bild = b"\xFF\xD8\xFF\xDB\0\x03x\xFF\xC0\0\x03x\xFF\xDA\0\x03xdata\xFF\xD9";
        let mut film = b"RIFF skr\xFF\xD8\xFF\0p".to_vec();
        film.extend(bild);
        film.extend(b"mer");
        assert_eq!(hitta_jpeg(&film), Some(&bild[..]));
        assert_eq!(hitta_jpeg(&film[..film.len() - 5]), None);
        assert_eq!(hitta_jpeg(b""), None);
    }

    #[test]
    fn filandelsen_avgor_vad_som_visas() {
        for namn in ["A.TIF", "a.mov", "a.AVI", "a.nef", "a.jpg", "a.heic"] {
            assert!(kan_ha_bild(Path::new(namn)), "{namn}");
        }
        for namn in ["a.txt", "a", "a.wav", "a.xmp"] {
            assert!(!kan_ha_bild(Path::new(namn)), "{namn}");
        }
    }
}
