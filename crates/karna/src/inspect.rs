//! Läser innehållet i filer: kontrollsummor och bilddata i JPEG.

use std::io::{self, BufRead, BufReader, Read};

use crate::kalla::Lasfel;
use crate::system::Sha256;

pub type Summa = [u8; 32];

const BUFFERT: usize = 1 << 20;

#[derive(Debug, PartialEq, Eq)]
pub enum Innehallsfel {
    Avbruten,
    Las(Lasfel),
}

impl From<io::Error> for Innehallsfel {
    fn from(fel: io::Error) -> Self {
        Self::Las(fel.into())
    }
}

/// Läser en summa skriven med 64 hexadecimala siffror.
pub fn summa_av_text(text: &str) -> Option<Summa> {
    let mut summa = [0; 32];
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    for (i, byte) in summa.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(summa)
}

pub fn summa_som_text(summa: &Summa) -> String {
    summa.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Kontrollsumma för hela filen. `fortsatt` anropas för varje läst del.
pub fn filsumma(mut fil: impl Read, fortsatt: &dyn Fn() -> bool) -> Result<Summa, Innehallsfel> {
    let mut sha = Sha256::ny()?;
    let mut buffert = vec![0; BUFFERT];
    loop {
        if !fortsatt() {
            return Err(Innehallsfel::Avbruten);
        }
        match fil.read(&mut buffert) {
            Ok(0) => return Ok(sha.klar()?),
            Ok(n) => sha.mata(&buffert[..n])?,
            Err(fel) if fel.kind() == io::ErrorKind::Interrupted => {}
            Err(fel) => return Err(fel.into()),
        }
    }
}

/// Kontrollsumma för en JPEG utan dess bildinformation.
///
/// EXIF, XMP, IPTC, färgprofil och kommentarer räknas som bildinformation.
/// Allt annat räknas som bilddata, även det som ligger efter bildens slut.
/// Ger `None` om filen inte är en hel JPEG.
pub fn jpegsumma(
    fil: impl Read,
    fortsatt: &dyn Fn() -> bool,
) -> Result<Option<Summa>, Innehallsfel> {
    let mut lasare = Jpeglasare {
        fil: BufReader::with_capacity(BUFFERT, fil),
        sha: Sha256::ny()?,
        fortsatt,
    };
    match lasare.las() {
        Ok(()) => Ok(Some(lasare.sha.klar()?)),
        Err(Jpegfel::Trasig) => Ok(None),
        Err(Jpegfel::Innehall(fel)) => Err(fel),
    }
}

enum Jpegfel {
    Trasig,
    Innehall(Innehallsfel),
}

impl From<io::Error> for Jpegfel {
    fn from(fel: io::Error) -> Self {
        if fel.kind() == io::ErrorKind::UnexpectedEof {
            Self::Trasig
        } else {
            Self::Innehall(fel.into())
        }
    }
}

struct Jpeglasare<'a, R> {
    fil: BufReader<R>,
    sha: Sha256,
    fortsatt: &'a dyn Fn() -> bool,
}

impl<R: Read> Jpeglasare<'_, R> {
    fn las(&mut self) -> Result<(), Jpegfel> {
        if self.tva_byte()? != [0xFF, 0xD8] {
            return Err(Jpegfel::Trasig);
        }
        let mut har_bilddata = false;
        let mut markor = self.nasta_markor()?;
        loop {
            match markor {
                // Bildens slut.
                0xD9 if har_bilddata => return self.resten(),
                0xD8 | 0xD9 | 0x00 => return Err(Jpegfel::Trasig),
                // Markörer utan innehåll.
                0x01 | 0xD0..=0xD7 => markor = self.nasta_markor()?,
                _ => {
                    self.segment(markor)?;
                    markor = if markor == 0xDA {
                        har_bilddata = true;
                        self.komprimerad_data()?
                    } else {
                        self.nasta_markor()?
                    };
                }
            }
        }
    }

    fn tva_byte(&mut self) -> Result<[u8; 2], Jpegfel> {
        let mut byte = [0; 2];
        self.fil.read_exact(&mut byte)?;
        Ok(byte)
    }

    fn en_byte(&mut self) -> Result<u8, Jpegfel> {
        let mut byte = [0];
        self.fil.read_exact(&mut byte)?;
        Ok(byte[0])
    }

    fn nasta_markor(&mut self) -> Result<u8, Jpegfel> {
        if self.en_byte()? != 0xFF {
            return Err(Jpegfel::Trasig);
        }
        self.markor_efter_ff()
    }

    fn markor_efter_ff(&mut self) -> Result<u8, Jpegfel> {
        // Flera FF i rad är tillåten utfyllnad.
        loop {
            match self.en_byte()? {
                0xFF => {}
                markor => return Ok(markor),
            }
        }
    }

    fn segment(&mut self, markor: u8) -> Result<(), Jpegfel> {
        let langd = self.tva_byte()?;
        let antal = u16::from_be_bytes(langd)
            .checked_sub(2)
            .ok_or(Jpegfel::Trasig)?;
        let mut data = vec![0; usize::from(antal)];
        self.fil.read_exact(&mut data)?;
        // APP14 från Adobe styr hur färgerna avkodas och hör till bilden.
        let bildinformation = matches!(markor, 0xE0..=0xED | 0xEF | 0xFE);
        if !bildinformation {
            self.sha.mata(&[0xFF, markor])?;
            self.sha.mata(&langd)?;
            self.sha.mata(&data)?;
        }
        Ok(())
    }

    /// Läser fram till nästa markör och returnerar den.
    fn komprimerad_data(&mut self) -> Result<u8, Jpegfel> {
        loop {
            self.kontrollera_avbrott()?;
            let buffert = self.fil.fill_buf()?;
            if buffert.is_empty() {
                return Err(Jpegfel::Trasig);
            }
            let slut = buffert.iter().position(|&b| b == 0xFF);
            let antal = slut.unwrap_or(buffert.len());
            self.sha.mata(&buffert[..antal])?;
            self.fil.consume(antal);
            if slut.is_none() {
                continue;
            }
            self.fil.consume(1);
            match self.markor_efter_ff()? {
                // FF 00 är en vanlig FF i datan, D0–D7 är omstarter.
                byte @ (0x00 | 0xD0..=0xD7) => self.sha.mata(&[0xFF, byte])?,
                markor => return Ok(markor),
            }
        }
    }

    fn resten(&mut self) -> Result<(), Jpegfel> {
        self.sha.mata(&[0xFF, 0xD9])?;
        loop {
            self.kontrollera_avbrott()?;
            let buffert = self.fil.fill_buf()?;
            if buffert.is_empty() {
                return Ok(());
            }
            self.sha.mata(buffert)?;
            let antal = buffert.len();
            self.fil.consume(antal);
        }
    }

    fn kontrollera_avbrott(&self) -> Result<(), Jpegfel> {
        if (self.fortsatt)() {
            Ok(())
        } else {
            Err(Jpegfel::Innehall(Innehallsfel::Avbruten))
        }
    }
}
