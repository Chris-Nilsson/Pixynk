//! Förklarar varför två versioner av en bild skiljer: uppgifter ur filerna, och
//! vad som är annorlunda i själva bilderna.

use karna::analys::{analysera, Analys, Form, Stalle, Stallen, Utseende};
use karna::bild::{bildpunkter, Format};
use karna::exiftool::Exiftool;
use karna::kalla::{Diskkalla, Kalla};
use karna::skriv;
use karna::text::{Sprak, Text};
use serde::Serialize;
use serde_json::Value;

use crate::granskning::Version;
use crate::korning::{Plats, Svar};

/// En rad i tabellen under bilderna.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Uppgift {
    pub namn: Text,
    pub a: Option<Text>,
    pub b: Option<Text>,
    /// Hör till kamerans inställningar, som sällan förklarar en skillnad.
    pub kamera: bool,
}

/// Vad som skiljer mellan bilderna, i ord.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Beskrivning {
    pub rader: Vec<Text>,
    pub stallen: Vec<Ring>,
}

/// Ett ställe att ringa in. Delar av bildens bredd och höjd.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Ring {
    pub x: f64,
    pub y: f64,
    /// En del av bredden.
    pub r: f64,
}

impl Beskrivning {
    /// För en fil i papperskorgen och den som ersatte den.
    pub fn av_versioner(mut self) -> Self {
        let byt = |text: &str, ord: [[&str; 2]; 2]| {
            let mut ut = text.to_owned();
            for [fran, till] in ord {
                ut = ut.replace(fran, till);
            }
            let mut tecken = ut.chars();
            let forsta = tecken.next().map(char::to_uppercase);
            forsta.into_iter().flatten().chain(tecken).collect()
        };
        for rad in &mut self.rader {
            rad.sv = byt(&rad.sv, [["Källa", "den gamla"], ["Mål", "den nya"]]);
            rad.en = byt(
                &rad.en,
                [["Source", "the old one"], ["Target", "the new one"]],
            );
        }
        self
    }
}

/// Ett halvt varv är lika åt båda hållen.
fn vridning(grader: u16, s: Sprak) -> String {
    match grader {
        180 => skriv!(s, "180 grader", "180 degrees"),
        _ => skriv!(s, "{grader} grader medurs", "{grader} degrees clockwise"),
    }
}

impl Svar {
    fn fil_om_den_finns(&self, plats: Plats) -> Option<(&Diskkalla, Version)> {
        self.fil(plats)
            .ok()
            .filter(|(_, version)| !version.bara_i_molnet)
    }

    /// Uppgifter ur bilderna på en rad. Tomt utan ExifTool.
    pub fn uppgifter(&self, par: usize, rad: usize, exiftool: Option<&Exiftool>) -> Vec<Uppgift> {
        let las = |b: bool| {
            let (kalla, version) = self.fil_om_den_finns(Plats { par, rad, b })?;
            Exifdata::las(kalla, &version, exiftool?)
        };
        let (a, b) = std::thread::scope(|trad| {
            let a = trad.spawn(|| las(false));
            (a.join().ok().flatten(), las(true))
        });
        uppgifter(a.as_ref(), b.as_ref())
    }

    /// Jämför bilderna punkt för punkt. Tomt om de inte går att avkoda.
    pub fn beskriv(
        &self,
        par: usize,
        rad: usize,
        exiftool: Option<&Exiftool>,
    ) -> Result<Beskrivning, Text> {
        let las = |b: bool| -> Result<_, Text> {
            let Some((kalla, version)) = self.fil_om_den_finns(Plats { par, rad, b }) else {
                return Ok(None);
            };
            // En annan disk kan ha fått samma bokstav sedan jämförelsen.
            kalla.kontrollera_rot().map_err(|fel| fel.0)?;
            let Some(yta) = bildpunkter(kalla, &version.plats).map_err(|fel| fel.0)? else {
                return Ok(None);
            };
            let profil = exiftool
                .and_then(|e| Exifdata::las(kalla, &version, e))
                .and_then(|data| data.fargprofil());
            Ok(Some((yta, profil)))
        };
        let (a, b) = std::thread::scope(|trad| {
            let a = trad.spawn(|| las(false));
            (a.join(), las(true))
        });
        let a = a.unwrap_or(Ok(None))?;
        let (Some((a, profil_a)), Some((b, profil_b))) = (a, b?) else {
            return Ok(Beskrivning::default());
        };
        let matt = [(a.bredd, a.hojd), (b.bredd, b.hojd)];
        Ok(beskriv(&analysera(&a, &b), matt, [profil_a, profil_b]))
    }
}

/// Det som ExifTool svarade om en bild.
struct Exifdata {
    data: Value,
    tiff: bool,
}

impl Exifdata {
    fn las(kalla: &Diskkalla, version: &Version, exiftool: &Exiftool) -> Option<Self> {
        // En film kan vara mycket stor, och hela filen skulle behöva läsas.
        if Format::av_sokvag(&version.plats) == Format::Annat {
            return None;
        }
        let svar = exiftool
            .beskrivning(&mut *kalla.oppna(&version.plats).ok()?)
            .ok()?;
        let andelse = version.plats.extension()?.to_str()?.to_lowercase();
        Self::tolka(&svar, andelse.starts_with("tif"))
    }

    fn tolka(svar: &[u8], tiff: bool) -> Option<Self> {
        let svar: Value = serde_json::from_slice(svar).ok()?;
        Some(Self {
            data: svar.get(0)?.clone(),
            tiff,
        })
    }

    /// Alla värden för en uppgift, från den första platsen där den finns.
    fn lista(&self, namn: &[&str]) -> Vec<String> {
        let text = |v: &Value| match v {
            Value::String(text) => text.trim().to_owned(),
            Value::Null => String::new(),
            v => v.to_string(),
        };
        namn.iter()
            .map(|namn| match &self.data[*namn] {
                Value::Array(alla) => alla.iter().map(text).filter(|t| !t.is_empty()).collect(),
                v => Vec::from_iter(Some(text(v)).filter(|t| !t.is_empty())),
            })
            .find(|alla: &Vec<String>| !alla.is_empty())
            .unwrap_or_default()
    }

    fn text(&self, namn: &[&str]) -> Option<String> {
        Some(self.lista(namn).join(", ")).filter(|text| !text.is_empty())
    }

    /// Kan vara kamerans egen programvara.
    fn program(&self) -> Option<String> {
        let mut alla = self.lista(&["EXIF:Software"]);
        for namn in self.lista(&["XMP:CreatorTool"]) {
            if !alla.contains(&namn) {
                alla.push(namn);
            }
        }
        Some(alla.join(", ")).filter(|text| !text.is_empty())
    }

    fn redigerad(&self) -> Option<String> {
        ["XMP:MetadataDate", "XMP:ModifyDate", "EXIF:ModifyDate"]
            .iter()
            .filter_map(|namn| self.text(&[namn]))
            .map(|tid| datum(&tid))
            .max()
    }

    /// Stegen som till exempel Photoshop och Lightroom skriver i filen.
    fn historik(&self) -> Option<Text> {
        let steg = self.lista(&["XMP:HistoryAction"]);
        let sista = steg.last()?.clone();
        let program = self.lista(&["XMP:HistorySoftwareAgent"]).pop();
        let tid = self.lista(&["XMP:HistoryWhen"]).pop();
        Some(Text::av(|s| {
            let vad = match &*sista {
                "saved" => s.valj("sparad", "saved"),
                "created" => s.valj("skapad", "created"),
                "converted" => s.valj("konverterad", "converted"),
                "derived" => s.valj("skapad ur en annan fil", "derived from another file"),
                "edited" => s.valj("redigerad", "edited"),
                annat => annat,
            };
            let mut text = skriv!(s, "{} steg, sist {vad}", "{} steps, last {vad}", steg.len());
            if let Some(program) = &program {
                text += &skriv!(s, " i {program}", " in {program}");
            }
            if let Some(tid) = &tid {
                text += &format!(" {}", datum(tid));
            }
            text
        }))
    }

    fn fargprofil(&self) -> Option<String> {
        self.text(&["ICC_Profile:ProfileDescription"]).or_else(|| {
            // Utan profil anger filen bara om den är sRGB eller något annat.
            self.text(&["EXIF:ColorSpace"])
                .filter(|namn| namn != "Uncalibrated")
        })
    }

    fn bitdjup(&self) -> Option<Text> {
        let bitar = self.text(&["EXIF:BitsPerSample", "File:BitsPerSample"])?;
        let bitar = bitar.split([' ', ',']).next()?.to_owned();
        Some(Text::av(|s| {
            skriv!(s, "{bitar} bitar per färg", "{bitar} bits per colour")
        }))
    }
}

/// `2025:01:02 12:00:00` med vanliga streck i datumet.
fn datum(tid: &str) -> String {
    tid.replacen(':', "-", 2)
}

fn uppgifter(a: Option<&Exifdata>, b: Option<&Exifdata>) -> Vec<Uppgift> {
    let mut rader = Vec::new();
    let mut rad = |kamera: bool, sv: &str, en: &str, las: &dyn Fn(&Exifdata) -> Option<Text>| {
        let (a, b) = (a.and_then(las), b.and_then(las));
        if a.is_some() || b.is_some() {
            let namn = Text::ny(sv, en);
            rader.push(Uppgift { namn, a, b, kamera });
        }
    };
    let lika = |text: Option<String>| text.map(|t| Text::lika(&t));
    rad(false, "Program", "Software", &|e| lika(e.program()));
    rad(false, "Senast redigerad", "Last edited", &|e| {
        lika(e.redigerad())
    });
    rad(false, "Redigeringssteg", "Editing steps", &|e| e.historik());
    rad(false, "Färgprofil", "Colour profile", &|e| {
        lika(e.fargprofil())
    });
    rad(false, "Bitdjup", "Bit depth", &|e| e.bitdjup());
    rad(false, "Komprimering", "Compression", &|e| {
        lika(e.text(&["EXIF:Compression"]).filter(|_| e.tiff))
    });
    let falt: [(bool, &str, &str, &[&str]); 12] = [
        (false, "Betyg", "Rating", &["XMP:Rating", "EXIF:Rating"]),
        (false, "Etikett", "Label", &["XMP:Label"]),
        (
            false,
            "Nyckelord",
            "Keywords",
            &["XMP:Subject", "IPTC:Keywords"],
        ),
        (false, "Titel", "Title", &["XMP:Title", "IPTC:ObjectName"]),
        (
            false,
            "Bildtext",
            "Caption",
            &[
                "XMP:Description",
                "IPTC:Caption-Abstract",
                "EXIF:ImageDescription",
            ],
        ),
        (false, "Position", "Position", &["Composite:GPSPosition"]),
        (
            false,
            "Upphovsrätt",
            "Copyright",
            &["EXIF:Copyright", "XMP:Rights"],
        ),
        (
            true,
            "Objektiv",
            "Lens",
            &["EXIF:LensModel", "Composite:LensID", "XMP:LensModel"],
        ),
        (true, "Slutartid", "Shutter speed", &["EXIF:ExposureTime"]),
        (true, "Bländare", "Aperture", &["EXIF:FNumber"]),
        (true, "ISO", "ISO", &["EXIF:ISO"]),
        (true, "Brännvidd", "Focal length", &["EXIF:FocalLength"]),
    ];
    for (kamera, sv, en, namn) in falt {
        rad(kamera, sv, en, &|e| {
            // 0 betyder att bilden inte har fått något betyg.
            let text = e.text(namn).filter(|t| sv != "Betyg" || t != "0")?;
            Some(match sv {
                "Slutartid" => Text::lika(&format!("{text} s")),
                "Bländare" => Text::lika(&format!("f/{text}")),
                _ => Text::lika(&text),
            })
        });
    }
    rader
}

/// Så stora skillnader nämns. Mindre kan bero på en ny JPEG-sparning.
const LJUS: f64 = 0.12;
const DEL_AV_LJUSET: f64 = 0.4;
const KANTER: f64 = 0.2;
const KVOT: f64 = 1.07;
const VARME: f64 = 3.0;
const DETALJER: f64 = 1.18;

fn den(a: bool, s: Sprak) -> &'static str {
    if a {
        s.valj("Källa", "Source")
    } else {
        s.valj("Mål", "Target")
    }
}

fn beskriv(
    analys: &Analys,
    matt: [(usize, usize); 2],
    profiler: [Option<String>; 2],
) -> Beskrivning {
    let mut rader = Vec::new();
    let [a, b] = matt;
    let olika_storlek = |s: Sprak| {
        skriv!(
            s,
            "Källa är {} × {} och Mål är {} × {} bildpunkter",
            "Source is {} × {} and Target is {} × {} pixels",
            a.0,
            a.1,
            b.0,
            b.1
        )
    };
    match analys.form {
        Form::Samma => {}
        Form::Storlek => rader.push(Text::av(|s| {
            skriv!(
                s,
                "Samma motiv, men olika storlek: {}.",
                "Same subject, but different size: {}.",
                olika_storlek(s)
            )
        })),
        Form::Vriden(grader) => rader.push(Text::av(|s| {
            skriv!(
                s,
                "Mål är samma bild som Källa, men vriden {}.",
                "Target is the same picture as Source, but rotated {}.",
                vridning(grader, s)
            )
        })),
        Form::Spegelvand => rader.push(Text::ny(
            "Mål är samma bild som Källa, men spegelvänd.",
            "Target is the same picture as Source, but mirrored.",
        )),
        Form::Beskuren { a_ar_mindre, andel } => rader.push(Text::av(|s| {
            skriv!(
                s,
                "{} är troligen beskuren. Ungefär {:.0} % av bilden i {} är kvar.",
                "{} is probably cropped. About {:.0}% of the picture in {} remains.",
                den(a_ar_mindre, s),
                andel * 100.0,
                den(!a_ar_mindre, s)
            )
        })),
        Form::Okand => {
            rader.push(Text::ny(
                "Motiven gick inte att passa ihop. Bilderna är olika eller mycket ändrade.",
                "The subjects could not be matched. The pictures are different or heavily changed.",
            ));
            if a != b {
                rader.push(Text::av(|s| olika_storlek(s) + "."));
            }
        }
    }
    let Some(u) = &analys.utseende else {
        if !matches!(analys.form, Form::Okand) {
            rader.push(Text::ny(
                "Därför är inte ljus, färger och detaljer jämförda.",
                "Light, colours and details have therefore not been compared.",
            ));
        }
        return Beskrivning {
            rader,
            stallen: Vec::new(),
        };
    };

    let fore = rader.len();
    if let [Some(x), Some(y)] = &profiler {
        if x != y {
            rader.push(Text::av(|s| {
                skriv!(
                    s,
                    "Samma motiv, men olika färgprofil: {x} i Källa och {y} i Mål. Färgerna är omräknade innan \
                     bilderna jämförs.",
                    "Same subject, but different colour profiles: {x} in Source and {y} in Target. The colours are \
                     converted before the pictures are compared."
                )
            }));
        }
    }
    let efter_profil = rader.len();
    utseende(u, &mut rader);
    let mut stallen = Vec::new();
    match &u.stallen {
        Stallen::Fa(funna) => {
            stallen = funna.iter().map(ring).collect();
            if !funna.is_empty() {
                rader.push(Text::av(|s| beskriv_stallen(funna, s)));
            }
        }
        Stallen::Manga => rader.push(Text::ny(
            "Så många ställen skiljer att de inte ringas in. Bilden kan vara mycket redigerad, \
             eller lite förskjuten eller vriden.",
            "So many places differ that they are not circled. The picture may be heavily edited, \
             or slightly shifted or rotated.",
        )),
    }
    if rader.len() == efter_profil {
        let annat = !rader.is_empty();
        rader.push(Text::av(|s| {
            let borjan = if annat {
                s.valj("I övrigt ser bilderna", "Otherwise the pictures look")
            } else {
                s.valj("Bilderna ser", "The pictures look")
            };
            if u.andel < 0.0001 {
                skriv!(
                    s,
                    "{borjan} likadana ut. Skillnaden ligger i filen, inte i det som syns.",
                    "{borjan} the same. The difference is in the file, not in what is visible."
                )
            } else {
                skriv!(
                    s,
                    "{borjan} likadana ut. Det som skiljer är så lite att det troligen bara beror på \
                     hur filen är sparad.",
                    "{borjan} the same. What differs is so little that it is probably only due to \
                     how the file was saved."
                )
            }
        }));
    } else if fore == 0 && efter_profil == 0 {
        rader.insert(
            0,
            Text::ny(
                "Samma motiv, men bilden är ändrad:",
                "Same subject, but the picture has been changed:",
            ),
        );
    }
    Beskrivning { rader, stallen }
}

fn ring(stalle: &Stalle) -> Ring {
    // Ringen ska gå att se, och inte skymma det den visar.
    Ring {
        x: stalle.x,
        y: stalle.y,
        r: (stalle.r * 1.3).max(0.025),
    }
}

fn beskriv_stallen(stallen: &[Stalle], s: Sprak) -> String {
    let mut text = match stallen {
        [_] => skriv!(
            s,
            "Ett ställe skiljer mer än resten. Det är inringat i bilderna.",
            "One place differs more than the rest. It is circled in the pictures."
        ),
        _ => skriv!(
            s,
            "{} ställen skiljer mer än resten. De är inringade i bilderna.",
            "{} places differ more than the rest. They are circled in the pictures.",
            stallen.len()
        ),
    };
    for a in [true, false] {
        let antal = stallen.iter().filter(|x| x.mest_i_a == Some(a)).count();
        if antal > 0 {
            text += &skriv!(
                s,
                " {} finns det troligen något i {} som saknas i {}.",
                " {} there is probably something in {} that is missing in {}.",
                match (antal == stallen.len(), antal) {
                    (true, _) => s.valj("Där", "There").to_owned(),
                    (false, 1) => s.valj("På ett av dem", "At one of them").to_owned(),
                    (false, n) => skriv!(s, "På {n} av dem", "At {n} of them"),
                },
                den(a, s),
                den(!a, s)
            );
        }
    }
    text
}

fn utseende(u: &Utseende, rader: &mut Vec<Text>) {
    let mut lagg = |text: &dyn Fn(Sprak) -> String| rader.push(Text::av(text));
    match u.svartvit {
        [true, false] | [false, true] => {
            let a = u.svartvit[0];
            lagg(&|s| {
                skriv!(
                    s,
                    "{} är svartvit och {} har färg.",
                    "{} is black and white and {} has colour.",
                    den(a, s),
                    den(!a, s)
                )
            });
        }
        _ => {}
    }
    let kanter = u.stallen != Stallen::Manga && u.kanter.abs() >= KANTER;
    if u.ljus.abs() >= LJUS {
        lagg(&|s| {
            skriv!(
                s,
                "{} är ljusare, {}.",
                "{} is brighter, {}.",
                den(u.ljus > 0.0, s),
                steg(u.ljus, s)
            )
        });
    }
    if kanter {
        lagg(&|s| {
            skriv!(
                s,
                "{} är ljusare mot kanterna, {} i hörnen jämfört med mitten.",
                "{} is brighter towards the edges, {} in the corners compared with the middle.",
                den(u.kanter > 0.0, s),
                steg(u.kanter, s)
            )
        });
    } else {
        // Ljusare kanter ändrar också de mörka partierna, som ofta ligger där.
        for (del, sv, en) in [
            (u.skuggor, "mörka", "dark"),
            (u.hogdagrar, "ljusa", "bright"),
        ] {
            let mer = del - u.ljus;
            if mer.abs() >= DEL_AV_LJUSET {
                lagg(&|s| {
                    skriv!(
                        s,
                        "De {sv} partierna är ljusare i {} än i {}, jämfört med resten av bilden.",
                        "The {en} parts are brighter in {} than in {}, compared with the rest of \
                         the picture.",
                        den(mer > 0.0, s),
                        den(mer < 0.0, s)
                    )
                });
            }
        }
    }
    let kvot = |v: f64, grans: f64| (v >= grans || v <= 1.0 / grans).then_some(v > 1.0);
    if let Some(a) = kvot(u.kontrast, KVOT).filter(|_| !kanter) {
        lagg(&|s| {
            skriv!(
                s,
                "{} har starkare kontrast.",
                "{} has stronger contrast.",
                den(a, s)
            )
        });
    }
    if let Some(a) = kvot(u.farg, KVOT) {
        lagg(&|s| {
            skriv!(
                s,
                "{} har starkare färger.",
                "{} has stronger colours.",
                den(a, s)
            )
        });
    }
    if let Some(varme) = u.varme.filter(|v| v.abs() >= VARME) {
        lagg(&|s| {
            skriv!(
                s,
                "{} har troligen varmare ton (mer gult och rött).",
                "{} probably has a warmer tone (more yellow and red).",
                den(varme > 0.0, s)
            )
        });
    }
    if let Some(a) = kvot(u.detaljer, DETALJER).filter(|_| u.stallen != Stallen::Manga) {
        lagg(&|s| {
            skriv!(
                s,
                "{} är troligen skarpare, eller har mer brus.",
                "{} is probably sharper, or has more noise.",
                den(a, s)
            )
        });
    }
}

/// Exponeringssteg i ord. Små tal är osäkra, så de avrundas.
fn steg(v: f64, s: Sprak) -> String {
    let v = v.abs();
    if v >= 2.0 {
        return s.valj("mer än två steg", "more than two stops").to_owned();
    }
    let tal = format!("{v:.1}");
    skriv!(
        s,
        "ungefär {} steg",
        "about {} stops",
        s.valj(&tal.replace('.', ","), &tal)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lika() -> Utseende {
        Utseende {
            andel: 0.0,
            svartvit: [false; 2],
            ljus: 0.0,
            skuggor: 0.0,
            hogdagrar: 0.0,
            kanter: 0.0,
            kontrast: 1.0,
            farg: 1.0,
            varme: Some(0.0),
            detaljer: 1.0,
            stallen: Stallen::Fa(Vec::new()),
        }
    }

    fn text(form: Form, utseende: Option<Utseende>, profiler: [&str; 2]) -> Vec<String> {
        let profiler = profiler.map(|p| Some(p.to_owned()).filter(|p| !p.is_empty()));
        let matt = [(6000, 4000), (3000, 2000)];
        let svar = beskriv(&Analys { form, utseende }, matt, profiler);
        svar.rader.into_iter().map(|rad| rad.sv).collect()
    }

    #[test]
    fn beskrivningen_sager_vad_som_skiljer() {
        let samma = |u: Utseende| text(Form::Samma, Some(u), ["sRGB", "sRGB"]);
        assert_eq!(
            samma(lika()),
            ["Bilderna ser likadana ut. Skillnaden ligger i filen, inte i det som syns."]
        );
        let rader = text(Form::Samma, Some(lika()), ["Adobe RGB", "sRGB"]);
        assert_eq!(
            rader[0],
            "Samma motiv, men olika färgprofil: Adobe RGB i Källa och sRGB i Mål. Färgerna är \
             omräknade innan bilderna jämförs."
        );
        assert!(rader[1].starts_with("I övrigt ser bilderna likadana ut."));

        let stalle = |mest_i_a| Stalle {
            x: 0.5,
            y: 0.5,
            r: 0.01,
            mest_i_a,
        };
        let u = Utseende {
            andel: 0.8,
            svartvit: [true, false],
            ljus: 0.67,
            skuggor: 2.4,
            kanter: 0.51,
            varme: None,
            detaljer: 0.8,
            stallen: Stallen::Fa(vec![stalle(Some(true)), stalle(None)]),
            ..lika()
        };
        assert_eq!(
            samma(u),
            [
                "Samma motiv, men bilden är ändrad:",
                "Källa är svartvit och Mål har färg.",
                "Källa är ljusare, ungefär 0,7 steg.",
                "Källa är ljusare mot kanterna, ungefär 0,5 steg i hörnen jämfört med mitten.",
                "Mål är troligen skarpare, eller har mer brus.",
                "2 ställen skiljer mer än resten. De är inringade i bilderna. På ett av dem finns \
                 det troligen något i Källa som saknas i Mål.",
            ]
        );
        let u = Utseende {
            hogdagrar: -0.6,
            kontrast: 0.9,
            farg: 1.2,
            varme: Some(-5.0),
            stallen: Stallen::Manga,
            ..lika()
        };
        assert_eq!(
            samma(u)[1..5],
            [
                "De ljusa partierna är ljusare i Mål än i Källa, jämfört med resten av bilden.",
                "Mål har starkare kontrast.",
                "Källa har starkare färger.",
                "Mål har troligen varmare ton (mer gult och rött).",
            ]
        );
    }

    #[test]
    fn beskrivningen_sager_hur_bilderna_passar_ihop() {
        let rader = text(Form::Storlek, Some(lika()), ["", ""]);
        assert!(
            rader[0].contains("6000 × 4000 och Mål är 3000 × 2000"),
            "{rader:?}"
        );
        assert_eq!(rader.len(), 2);
        let beskuren = Form::Beskuren {
            a_ar_mindre: false,
            andel: 0.72,
        };
        assert_eq!(
            text(beskuren, None, ["", ""]),
            [
                "Mål är troligen beskuren. Ungefär 72 % av bilden i Källa är kvar.",
                "Därför är inte ljus, färger och detaljer jämförda."
            ]
        );
        assert!(text(Form::Vriden(90), None, ["", ""])[0].contains("90 grader medurs"));
        let halvt = text(Form::Vriden(180), None, ["", ""])[0].clone();
        assert!(halvt.ends_with("vriden 180 grader."), "{halvt}");
        let versioner = Beskrivning {
            rader: vec![Text::lika(&halvt)],
            ..Beskrivning::default()
        };
        assert_eq!(
            versioner.av_versioner().rader[0].sv,
            "Den nya är samma bild som den gamla, men vriden 180 grader."
        );
        assert!(text(Form::Okand, None, ["", ""])[0].contains("gick inte att passa ihop"));
    }

    #[test]
    fn uppgifterna_ur_exiftool_tolkas() {
        let a = r#"[{"SourceFile": "-", "EXIF:Software": "ACDSee", "XMP:CreatorTool": "greycard",
            "EXIF:ModifyDate": "2026:12:27 19:12:23", "XMP:ModifyDate": "2026:12:26 23:36:25Z",
            "XMP:HistoryAction": ["created", "saved"], "XMP:HistoryWhen": ["x", "2026:01:02 03:04:05"],
            "XMP:HistorySoftwareAgent": "Photoshop", "XMP:Rating": 3, "XMP:Subject": ["Öland", 7],
            "EXIF:BitsPerSample": "16 16 16", "EXIF:ColorSpace": "Uncalibrated",
            "EXIF:Compression": "LZW", "EXIF:FNumber": 11.0, "EXIF:ExposureTime": "1/250"}]"#;
        let b = r#"[{"SourceFile": "-", "File:BitsPerSample": 8, "EXIF:ColorSpace": "sRGB"}]"#;
        let [a, b] = [(a, true), (b, false)].map(|(t, tiff)| Exifdata::tolka(t.as_bytes(), tiff));
        let rader = uppgifter(a.as_ref(), b.as_ref());
        let sv = |t: &Option<Text>| t.as_ref().map(|t| t.sv.clone()).unwrap_or_default();
        let rader: Vec<_> = rader
            .iter()
            .map(|r| (&*r.namn.sv, sv(&r.a), sv(&r.b), r.kamera))
            .collect();
        let rad = |namn, a: &str, b: &str, kamera| (namn, a.to_owned(), b.to_owned(), kamera);
        assert_eq!(
            rader,
            [
                rad("Program", "ACDSee, greycard", "", false),
                rad("Senast redigerad", "2026-12-27 19:12:23", "", false),
                rad(
                    "Redigeringssteg",
                    "2 steg, sist sparad i Photoshop 2026-01-02 03:04:05",
                    "",
                    false
                ),
                rad("Färgprofil", "", "sRGB", false),
                rad("Bitdjup", "16 bitar per färg", "8 bitar per färg", false),
                rad("Komprimering", "LZW", "", false),
                rad("Betyg", "3", "", false),
                rad("Nyckelord", "Öland, 7", "", false),
                rad("Slutartid", "1/250 s", "", true),
                rad("Bländare", "f/11.0", "", true),
            ]
        );
        assert!(uppgifter(None, None).is_empty());
        assert!(Exifdata::tolka(b"skrap", false).is_none());
    }
}
