//! Gör om kärnans bedömningar till meningar på svenska och engelska.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use karna::bild::{kan_ha_bild, Bildinfo};
use karna::compare::{Jamford, Krock, Okand, Par, Resultat, Samling, Sida, Skillnad};
use karna::datum::{Fotodatum, Orimlig, Tidpunkt};
use karna::judge::{Forslag, Osakert, Skal, Varning};
use karna::kalla::Tid;
use karna::lokal_tid;
use karna::plan::kontrollera_namn;
use karna::scan::{Fil, Nyckel};
use karna::skriv;
use karna::text::{Sprak, Text};
use serde::Serialize;

use crate::minne::nyckel;

/// Sidorna heter alltid Källa och Mål. Första sidan är Källa.
fn den(sida: Sida, s: Sprak) -> &'static str {
    match sida {
        Sida::A => s.valj("Källa", "Source"),
        Sida::B => s.valj("Mål", "Target"),
    }
}

fn mittemot(sida: Sida) -> Sida {
    match sida {
        Sida::A => Sida::B,
        Sida::B => Sida::A,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kategori {
    /// Den viktigaste varningen, oavsett vad som annars skiljer.
    FotodatumPaEnSida,
    Innehall,
    GarInteAttBedoma,
    Bildinformation,
    Datum,
    BaraPaA,
    BaraPaB,
    /// Samma sökväg, storlek och tid. Skiljer inte, och kopieras aldrig.
    Lika,
}

/// En rad i resultatet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Rad {
    pub kategori: Kategori,
    /// Om användaren behöver titta på raden.
    pub granska: bool,
    /// Saknas när kategorin säger allt.
    pub vad: Option<Text>,
    pub varningar: Vec<Text>,
    /// Kort form till listan: den bästa sidan, "a" eller "b".
    pub bast: Option<&'static str>,
    /// Börjar med "Kan inte avgöras" när underlaget är osäkert.
    pub forslag: Option<Text>,
    /// Varför raden inte kan väljas för kopiering. Saknas när det går.
    pub nekas: Option<Text>,
    pub a: Option<Version>,
    pub b: Option<Version>,
    /// Om det är en mapp utan filer. Den kopieras genom att den skapas.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mapp: bool,
    /// Om filens mapp också saknas på den andra sidan.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mappen_saknas: bool,
    /// Sidorna där bilden inte är hel. Den får aldrig ersätta en hel bild av
    /// sig själv.
    #[serde(skip)]
    pub trasig: Vec<Sida>,
    /// Bara tiden skiljer, med en timme. Så blir det när klockan ställs om.
    #[serde(skip)]
    pub en_timme: bool,
}

/// En fil, eller en mapp utan filer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Version {
    pub sokvag: String,
    /// Den exakta sökvägen. Namnet ovan kan ha tecken som inte går att visa.
    #[serde(skip)]
    pub plats: PathBuf,
    #[serde(skip)]
    pub bara_i_molnet: bool,
    /// Om det kan finnas en bild att visa.
    pub bild: bool,
    pub storlek: Option<u64>,
    /// Den exakta ändringstiden, till planfilen.
    #[serde(skip)]
    pub tid: Option<Tid>,
    /// I datorns tidszon. Saknas om tiden är orimlig.
    pub andrad: Option<String>,
    pub fotodatum: Option<Text>,
    pub kamera: Option<String>,
    pub matt: Option<String>,
}

/// Alla rader, det viktigaste först och sedan i mappordning.
pub fn rader(resultat: &Resultat) -> Vec<Rad> {
    let mut rader: Vec<Rad> = resultat.skillnader.iter().map(rad).collect();
    rader.extend(resultat.krockar.iter().map(krock));
    rader.extend(resultat.okanda.iter().map(okand));
    let mappar = &resultat.mappar;
    let saknas = |ensamma: &BTreeSet<Nyckel>, fil: &Fil| {
        let mapp = fil.sokvag.parent().unwrap_or(Path::new(""));
        !ensamma.is_empty() && ensamma.contains(&nyckel(mapp))
    };
    rader.extend(resultat.bara_pa_a.iter().map(|fil| Rad {
        a: Some(version(fil, None)),
        mappen_saknas: saknas(&mappar.bara_pa_a, fil),
        ..tom(Kategori::BaraPaA)
    }));
    rader.extend(resultat.bara_pa_b.iter().map(|fil| Rad {
        b: Some(version(fil, None)),
        mappen_saknas: saknas(&mappar.bara_pa_b, fil),
        ..tom(Kategori::BaraPaB)
    }));
    rader.extend(resultat.tomma_pa_a.iter().map(|plats| Rad {
        a: Some(mapp(plats)),
        ..tom_mapp(Sida::A)
    }));
    rader.extend(resultat.tomma_pa_b.iter().map(|plats| Rad {
        b: Some(mapp(plats)),
        ..tom_mapp(Sida::B)
    }));
    for rad in &mut rader {
        rad.nekas = rad.nekas.take().or_else(|| hinder(rad));
    }
    rader.sort_by_cached_key(|rad| {
        let plats = rad.a.as_ref().or(rad.b.as_ref()).map(|v| v.plats.clone());
        (rad.kategori as u8, plats)
    });
    rader
}

fn tom_mapp(sida: Sida) -> Rad {
    Rad {
        mapp: true,
        mappen_saknas: true,
        vad: Some(Text::av(|s| {
            skriv!(
                s,
                "Mappen finns bara i {} och har inga filer att jämföra.",
                "The folder is only in {} and has no files to compare.",
                den(sida, s)
            )
        })),
        ..tom(match sida {
            Sida::A => Kategori::BaraPaA,
            Sida::B => Kategori::BaraPaB,
        })
    }
}

/// Två filer som ser likadana ut.
pub fn likarad(par: &Par) -> Rad {
    let mut rad = Rad {
        a: Some(version(&par.a, None)),
        b: Some(version(&par.b, None)),
        ..tom(Kategori::Lika)
    };
    rad.nekas = hinder(&rad);
    rad
}

/// Kort form av en sådan rad, så att även hundratusentals går fort att skicka.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Lika {
    pub sokvag: String,
    pub storlek: u64,
    /// Ändringstiden i källan och i målet. De får skilja några sekunder.
    pub andrad: [Option<String>; 2],
    pub bild: [bool; 2],
    /// Namnet i målet, om det skrivs på ett annat sätt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sokvag_b: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nekas: Option<Text>,
}

impl Lika {
    pub fn ny(par: &Par) -> Self {
        let nekas = likarad(par).nekas;
        let [a, b] = [&par.a, &par.b].map(|fil| version(fil, None));
        Self {
            storlek: par.a.storlek,
            andrad: [a.andrad, b.andrad],
            bild: [a.bild, b.bild],
            sokvag_b: (a.sokvag != b.sokvag).then_some(b.sokvag),
            sokvag: a.sokvag,
            nekas,
        }
    }
}

/// Varför en fil som är bedömd ändå inte kan kopieras.
fn hinder(rad: &Rad) -> Option<Text> {
    // Namn som bara skiljer i stora och små bokstäver är samma fil för Windows.
    // Kopian får namnet från den sida den kommer ifrån, och den gamla filen
    // läggs i papperskorgen som vanligt.
    let versioner = [&rad.a, &rad.b].map(Option::as_ref);
    if let [Some(a), Some(b)] = versioner {
        if a.plats.parent() != b.plats.parent() {
            return Some(Text::ny(
                "Kan inte kopieras, eftersom mappens namn skrivs olika på de två sidorna.",
                "Cannot be copied, because the folder names are written differently on the two sides.",
            ));
        }
    }
    let version = versioner.into_iter().flatten().next()?;
    if versioner.into_iter().flatten().any(|v| v.bara_i_molnet) {
        return Some(Text::ny(
            "Kan inte kopieras, eftersom filen bara finns i molnet.",
            "Cannot be copied, because the file is only in the cloud.",
        ));
    }
    match version.plats.to_str() {
        Some(sokvag) => kontrollera_namn(sokvag).err(),
        None => kontrollera_namn("").err(),
    }
}

fn tom(kategori: Kategori) -> Rad {
    Rad {
        kategori,
        granska: false,
        vad: None,
        varningar: Vec::new(),
        bast: None,
        forslag: None,
        nekas: (kategori == Kategori::GarInteAttBedoma).then(obedomd),
        a: None,
        b: None,
        mapp: false,
        mappen_saknas: false,
        trasig: Vec::new(),
        en_timme: false,
    }
}

fn rad(j: &Jamford) -> Rad {
    let [info_a, info_b] = match &j.bild {
        Some([a, b]) => [Some(a), Some(b)],
        None => [None, None],
    };
    let varningar = &j.bedomning.varningar;
    let ensamt = |v: &Varning| matches!(v, Varning::GiltigtFotodatumBaraPa(_));
    let kategori = match j.skillnad {
        _ if varningar.iter().any(ensamt) => Kategori::FotodatumPaEnSida,
        Skillnad::Innehall { .. } => Kategori::Innehall,
        Skillnad::KundeInteLasas { .. } | Skillnad::OkandBilddata { .. } => {
            Kategori::GarInteAttBedoma
        }
        Skillnad::BaraBildinformation => Kategori::Bildinformation,
        Skillnad::BaraDatum { .. } => Kategori::Datum,
    };
    Rad {
        kategori,
        // Olika datum på annars lika filer är ofarligt.
        granska: kategori != Kategori::Datum || !varningar.is_empty(),
        vad: Some(Text::av(|s| skillnad(&j.skillnad, s))),
        varningar: varningar
            .iter()
            .map(|v| Text::av(|s| varning(v, s)))
            .collect(),
        bast: match &j.bedomning.forslag {
            Forslag::Bast(Sida::A, _) => Some("a"),
            Forslag::Bast(Sida::B, _) => Some("b"),
            Forslag::KanInteAvgoras(_) => None,
        },
        forslag: Some(Text::av(|s| forslag(&j.bedomning.forslag, s))),
        nekas: matches!(j.skillnad, Skillnad::KundeInteLasas { .. }).then(obedomd),
        a: Some(version(&j.par.a, info_a)),
        b: Some(version(&j.par.b, info_b)),
        mapp: false,
        mappen_saknas: false,
        trasig: match &j.skillnad {
            Skillnad::Innehall { trasig } => trasig.clone(),
            _ => Vec::new(),
        },
        en_timme: matches!(j.skillnad, Skillnad::BaraDatum { en_timme: true }),
    }
}

fn obedomd() -> Text {
    Text::ny(
        "Kan inte kopieras, eftersom filen inte gick att jämföra.",
        "Cannot be copied, because the file could not be compared.",
    )
}

fn krock(krock: &Krock) -> Rad {
    let namnen: Vec<_> = krock
        .a
        .iter()
        .chain(&krock.b)
        .map(|fil| fil.sokvag.display().to_string())
        .collect();
    Rad {
        granska: true,
        vad: Some(Text::av(|s| {
            skriv!(
                s,
                "Flera filer på samma sida har samma namn, förutom stora och små bokstäver. \
                 Därför är de inte jämförda: {}.",
                "Several files on the same side have the same name, apart from upper and lower \
                 case. They have therefore not been compared: {}.",
                namnen.join(", ")
            )
        })),
        a: krock.a.first().map(|fil| version(fil, None)),
        b: krock.b.first().map(|fil| version(fil, None)),
        ..tom(Kategori::GarInteAttBedoma)
    }
}

fn okand(okand: &Okand) -> Rad {
    let fil = Some(version(&okand.fil, None));
    let (a, b) = match okand.finns_pa {
        Sida::A => (fil, None),
        Sida::B => (None, fil),
    };
    Rad {
        granska: true,
        vad: Some(Text::av(|s| {
            skriv!(
                s,
                "Går inte att bedöma, eftersom {} inte kunde läsas i {}.",
                "Cannot be assessed, because {} could not be read in {}.",
                okand.olast.sokvag.display(),
                den(mittemot(okand.finns_pa), s)
            )
        })),
        a,
        b,
        ..tom(Kategori::GarInteAttBedoma)
    }
}

fn mapp(sokvag: &Path) -> Version {
    Version {
        sokvag: sokvag.display().to_string(),
        plats: sokvag.to_owned(),
        bara_i_molnet: false,
        bild: false,
        storlek: None,
        tid: None,
        andrad: None,
        fotodatum: None,
        kamera: None,
        matt: None,
    }
}

fn version(fil: &Fil, info: Option<&Bildinfo>) -> Version {
    Version {
        bara_i_molnet: fil.bara_i_molnet,
        bild: kan_ha_bild(&fil.sokvag) && !fil.bara_i_molnet,
        storlek: Some(fil.storlek),
        tid: Some(fil.andrad),
        andrad: lokal_tid(fil.andrad).map(tidpunkt),
        fotodatum: info.map(|info| match &info.fotodatum {
            Fotodatum::Giltigt(tid) | Fotodatum::Grundvarde(tid) | Fotodatum::Framtid(tid) => {
                Text::lika(&tidpunkt(*tid))
            }
            Fotodatum::Saknas => Text::ny("saknas", "missing"),
            Fotodatum::Ogiltigt(text) => {
                Text::av(|s| skriv!(s, "ogiltigt ({text})", "invalid ({text})"))
            }
        }),
        kamera: info.and_then(|info| info.kamera.clone()),
        matt: info
            .and_then(|info| info.matt)
            .map(|(bredd, hojd)| format!("{bredd} × {hojd}")),
        ..mapp(&fil.sokvag)
    }
}

pub fn tidpunkt(t: Tidpunkt) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.ar, t.manad, t.dag, t.timme, t.minut, t.sekund
    )
}

fn skillnad(skillnad: &Skillnad, s: Sprak) -> String {
    match skillnad {
        Skillnad::BaraDatum { en_timme: false } => skriv!(
            s,
            "Bara ändringsdatumet skiljer. Innehållet är lika.",
            "Only the modified date differs. The content is the same."
        ),
        Skillnad::BaraDatum { en_timme: true } => skriv!(
            s,
            "Bara ändringsdatumet skiljer, med en timme. Innehållet är lika.",
            "Only the modified date differs, by one hour. The content is the same."
        ),
        Skillnad::BaraBildinformation => skriv!(
            s,
            "Bilden är densamma, men bildinformationen skiljer.",
            "The picture is the same, but the picture information differs."
        ),
        Skillnad::Innehall { trasig } => match trasig[..] {
            [] => skriv!(s, "Innehållet skiljer.", "The content differs."),
            [sida] => skriv!(
                s,
                "Innehållet skiljer. Bilden i {} är inte hel.",
                "The content differs. The picture in {} is incomplete.",
                den(sida, s)
            ),
            _ => skriv!(
                s,
                "Innehållet skiljer. Ingen av bilderna är hel.",
                "The content differs. Both pictures are incomplete."
            ),
        },
        Skillnad::OkandBilddata { orsak } => skriv!(
            s,
            "Filerna är olika, men det gick inte att se om själva bilden skiljer. Orsak: {}.",
            "The files differ, but it was not possible to tell whether the picture itself \
             differs. Reason: {}.",
            orsak.0.pa(s)
        ),
        Skillnad::KundeInteLasas { sida, orsak } => skriv!(
            s,
            "Filen i {} kunde inte läsas: {}.",
            "The file in {} could not be read: {}.",
            den(*sida, s),
            orsak.0.pa(s)
        ),
    }
}

fn varning(varning: &Varning, s: Sprak) -> String {
    match varning {
        Varning::GiltigtFotodatumBaraPa(sida) => skriv!(
            s,
            "Bara bilden i {} har ett giltigt fotodatum.",
            "Only the picture in {} has a valid date taken.",
            den(*sida, s)
        ),
        Varning::Fotodatum(sida, foto) => {
            let i = den(*sida, s);
            match foto {
                Fotodatum::Saknas => {
                    skriv!(
                        s,
                        "Fotodatum saknas i {i}.",
                        "Date taken is missing in {i}."
                    )
                }
                Fotodatum::Ogiltigt(text) => skriv!(
                    s,
                    "Fotodatumet i {i} är ogiltigt: \"{text}\".",
                    "The date taken in {i} is invalid: \"{text}\"."
                ),
                Fotodatum::Grundvarde(tid) => skriv!(
                    s,
                    "Fotodatumet i {i} är {}. Så skriver kameror vars klocka inte är ställd.",
                    "The date taken in {i} is {}. Cameras write this when their clock is not set.",
                    tidpunkt(*tid)
                ),
                Fotodatum::Framtid(tid) => skriv!(
                    s,
                    "Fotodatumet i {i} ligger i framtiden: {}.",
                    "The date taken in {i} is in the future: {}.",
                    tidpunkt(*tid)
                ),
                Fotodatum::Giltigt(_) => skriv!(
                    s,
                    "Fotodatumet i {i} är giltigt.",
                    "The date taken in {i} is valid."
                ),
            }
        }
        Varning::AvvikerFranMapp(sida, tid) => skriv!(
            s,
            "Fotodatumet i {}, {}, stämmer inte med datumet i mappens namn.",
            "The date taken in {}, {}, does not match the date in the folder name.",
            den(*sida, s),
            tidpunkt(*tid)
        ),
        Varning::Andringstid(sida, fel) => skriv!(
            s,
            "Ändringsdatumet i {} ligger {}.",
            "The modified date in {} is {}.",
            den(*sida, s),
            match fel {
                Orimlig::Framtid => s.valj("i framtiden", "in the future"),
                Orimlig::FranFore1980 => s.valj("före 1980", "before 1980"),
            }
        ),
    }
}

fn forslag(forslag: &Forslag, s: Sprak) -> String {
    match forslag {
        Forslag::Bast(sida, skal) => {
            let (bast, annan) = (den(*sida, s), den(mittemot(*sida), s));
            let skal = match skal {
                Skal::GiltigtFotodatum { mappen_stammer } => {
                    let mappen = if *mappen_stammer {
                        s.valj(
                            " Datumet stämmer också med mappens namn.",
                            " The date also matches the folder name.",
                        )
                    } else {
                        ""
                    };
                    skriv!(
                        s,
                        "Den har ett giltigt fotodatum, och det har inte versionen i {annan}.{mappen}",
                        "It has a valid date taken, and the version in {annan} does not.{mappen}"
                    )
                }
                Skal::FotodatumStammerMedMapp => skriv!(
                    s,
                    "Fotodatumet stämmer med mappens namn, och det gör det inte i {annan}.",
                    "The date taken matches the folder name, and in {annan} it does not."
                ),
                Skal::HelBild => skriv!(
                    s,
                    "Bilden är hel, och det är den inte i {annan}.",
                    "The picture is complete, and in {annan} it is not."
                ),
            };
            skriv!(
                s,
                "Versionen i {bast} är troligen bäst. {skal}",
                "The version in {bast} is probably the best. {skal}"
            )
        }
        Forslag::KanInteAvgoras(osakert) => {
            let (sv, en) = match osakert {
                Osakert::LikaInnehall => {
                    let text = s.valj(
                        "Du förlorar inget innehåll, vilken du än behåller.",
                        "You lose no content, whichever one you keep.",
                    );
                    return text.to_owned();
                }
                Osakert::BildernaSkiljer => (
                    "Bilderna är olika. Titta på båda.",
                    "The pictures differ. Look at both.",
                ),
                Osakert::BadaTrasiga => {
                    ("Ingen av bilderna är hel.", "Both pictures are incomplete.")
                }
                Osakert::IngetGiltigtFotodatum => (
                    "Ingen av bilderna har ett giltigt fotodatum.",
                    "Neither picture has a valid date taken.",
                ),
                Osakert::SammaFotodatum => (
                    "Båda har samma giltiga fotodatum.",
                    "Both have the same valid date taken.",
                ),
                Osakert::OlikaFotodatum => (
                    "Bilderna har olika fotodatum, och mappens namn avgör inte vilket som är rätt.",
                    "The pictures have different dates taken, and the folder name does not settle \
                     which one is right.",
                ),
                Osakert::FotodatumAvvikerFranMapp => (
                    "Det enda giltiga fotodatumet stämmer inte med mappens namn.",
                    "The only valid date taken does not match the folder name.",
                ),
                Osakert::IngenBild => (
                    "Filen är inte en bild som appen kan bedöma.",
                    "The file is not a picture that the app can assess.",
                ),
                Osakert::OkandBilddata => (
                    "Det gick inte att jämföra själva bilderna.",
                    "The pictures themselves could not be compared.",
                ),
                Osakert::KundeInteLasas => (
                    "En av filerna kunde inte läsas.",
                    "One of the files could not be read.",
                ),
            };
            let orsak = s.valj(sv, en);
            skriv!(s, "Kan inte avgöras. {orsak}", "Cannot be decided. {orsak}")
        }
    }
}

pub fn samling(samling: &Samling) -> Text {
    let antal = samling.antal;
    let mapp = samling.mapp.display().to_string();
    Text::av(|s| {
        let (har, dar) = (den(samling.finns_pa, s), den(mittemot(samling.finns_pa), s));
        if samling.mappen_saknas {
            let (filer, files) = match antal {
                1 => ("1 fil".to_owned(), "1 file".to_owned()),
                _ => (format!("{antal} filer"), format!("{antal} files")),
            };
            return skriv!(
                s,
                "Mappen {mapp} med {filer} finns bara i {har}. \
                 Den kan vara ny, eller ha raderats i {dar}.",
                "The folder {mapp} with {files} is only in {har}. \
                 It may be new, or may have been deleted from {dar}."
            );
        }
        let var = if mapp.is_empty() {
            skriv!(
                s,
                "direkt i den valda mappen",
                "directly in the selected folder"
            )
        } else {
            skriv!(s, "i {mapp}", "in {mapp}")
        };
        skriv!(
            s,
            "{antal} filer {var} finns bara i {har}. \
             De kan vara nya, eller ha raderats i {dar}.",
            "{antal} files {var} are only in {har}. \
             They may be new, or may have been deleted from {dar}."
        )
    })
}
