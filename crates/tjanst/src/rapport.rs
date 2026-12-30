//! Rapporten som användaren kan spara, som HTML eller CSV.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use karna::compare::Sida;
use karna::kalla::Diskkalla;
use karna::text::{Sprak, Text};
use karna::{lokal_tid, skriv, VERSION};
use serde::Deserialize;

use crate::granskning::{tidpunkt, Kategori, Rad, Version};
use crate::korning::{nu, rubrik, Sammanfattning, Sidsumma, Svar, Utfall};
use crate::lager::spara_ny_fil;
use crate::profil::Mappar;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filformat {
    Html,
    Csv,
}

const KATEGORIER: [Kategori; 7] = [
    Kategori::FotodatumPaEnSida,
    Kategori::Innehall,
    Kategori::GarInteAttBedoma,
    Kategori::Bildinformation,
    Kategori::Datum,
    Kategori::BaraPaA,
    Kategori::BaraPaB,
];

/// Sparar rapporten i `mapp` och ger filens sökväg.
pub fn exportera(svar: &Svar, mapp: &str, format: Filformat, s: Sprak) -> Result<PathBuf, Text> {
    let tid = lokal_tid(nu()).map(tidpunkt).unwrap_or_default();
    let (text, andelse) = match format {
        Filformat::Html => (html(svar, &tid, s), "html"),
        Filformat::Csv => (csv(svar, s), "csv"),
    };
    let namn = format!(
        "Pixynk {}{}.{andelse}",
        filnamn(&svar.profil.namn),
        tid.replace(':', ".")
    );
    spara_utanfor(svar, mapp, &namn, &text)
}

/// Sparar en ny fil i en mapp som inte ingår i jämförelsen.
fn spara_utanfor(svar: &Svar, mapp: &str, namn: &str, text: &str) -> Result<PathBuf, Text> {
    // En mapp som inte gick att öppna vid jämförelsen kan ha kommit tillbaka.
    let igen: Vec<Diskkalla> = svar
        .profil
        .par
        .iter()
        .flat_map(|par| [&par.a, &par.b])
        .filter_map(|mapp| Diskkalla::ny(Path::new(&mapp.sokvag)).ok())
        .collect();
    let jamforda: Vec<&Diskkalla> = svar
        .par
        .iter()
        .filter_map(|par| par.mappar.as_ref())
        .flat_map(|(a, b)| [a, b])
        .chain(&igen)
        .collect();
    spara_ny_fil(Path::new(mapp), namn, text, &jamforda)
}

/// Bara tecken som alltid är tillåtna i ett filnamn, följt av mellanslag.
fn filnamn(profil: &str) -> String {
    let namn: String = profil
        .chars()
        .filter(|t| t.is_alphanumeric() || matches!(t, ' ' | '-' | '_'))
        .take(60)
        .collect();
    match namn.trim() {
        "" => String::new(),
        namn => format!("{namn} "),
    }
}

fn kategorinamn(kategori: Kategori, s: Sprak) -> &'static str {
    let (sv, en) = match kategori {
        Kategori::FotodatumPaEnSida => (
            "Giltigt fotodatum på bara en sida",
            "Valid date taken on one side only",
        ),
        Kategori::Innehall => ("Innehållet skiljer", "Content differs"),
        Kategori::GarInteAttBedoma => ("Går inte att bedöma", "Cannot be assessed"),
        Kategori::Bildinformation => (
            "Bara bildinformation skiljer",
            "Only picture information differs",
        ),
        Kategori::Datum => ("Bara datum skiljer", "Only dates differ"),
        Kategori::BaraPaA => ("Bara i Källa", "Only in Source"),
        Kategori::BaraPaB => ("Bara i Mål", "Only in Target"),
        Kategori::Lika => ("Ser likadana ut", "Look the same"),
    };
    s.valj(sv, en)
}

/// Skriver text så att den aldrig kan tolkas som HTML.
fn t(text: &str) -> String {
    let mut ut = String::with_capacity(text.len());
    for tecken in text.chars() {
        match tecken {
            '&' => ut.push_str("&amp;"),
            '<' => ut.push_str("&lt;"),
            '>' => ut.push_str("&gt;"),
            '"' => ut.push_str("&quot;"),
            '\'' => ut.push_str("&#39;"),
            _ => ut.push(tecken),
        }
    }
    ut
}

const STIL: &str = "body{font:15px/1.45 'Segoe UI',system-ui,sans-serif;max-width:75rem;\
margin:2rem auto;padding:0 1rem;color:#1c1f24}table{border-collapse:collapse;width:100%}\
th,td{padding:.3rem .8rem .3rem 0;text-align:left;vertical-align:top;\
border-bottom:1px solid #d5d9df;overflow-wrap:anywhere}h2{margin-top:2.5rem}\
.v{color:#7a4d00}.f{font-weight:600}.s{white-space:pre-line;color:#5b626d}";

fn html(svar: &Svar, tid: &str, s: Sprak) -> String {
    let profil = &svar.profil;
    let titel = match profil.namn.trim() {
        "" => "Pixynk".to_owned(),
        namn => format!("Pixynk: {}", t(namn)),
    };
    let mut ut = format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         style-src 'unsafe-inline'\"><title>{titel}</title><style>{STIL}</style></head>\
         <body><h1>{titel}</h1><p>{}</p>\n",
        s.valj("sv", "en"),
        t(&skriv!(
            s,
            "Rapporten sparades {tid} med Pixynk {VERSION}.",
            "The report was saved {tid} with Pixynk {VERSION}."
        ))
    );
    for (mappar, par) in profil.par.iter().zip(&svar.par) {
        stycke(&mut ut, "h2", &mappnamn(mappar, s));
        for varning in &par.varningar {
            varna(&mut ut, varning.pa(s));
        }
        match &par.utfall {
            Utfall::Klar(resultat) => sammanfattning(&mut ut, resultat, s),
            Utfall::GickInte(orsak) => {
                varna(
                    &mut ut,
                    &skriv!(
                        s,
                        "Mapparna jämfördes inte. {}",
                        "The folders were not compared. {}",
                        orsak.pa(s)
                    ),
                );
            }
            Utfall::Avbruten => varna(
                &mut ut,
                s.valj("Jämförelsen avbröts.", "The comparison was cancelled."),
            ),
        }
    }
    ut.push_str("</body></html>\n");
    ut
}

fn mappnamn(mappar: &Mappar, s: Sprak) -> String {
    skriv!(
        s,
        "{} och {}",
        "{} and {}",
        mappar.a.sokvag,
        mappar.b.sokvag
    )
}

fn stycke(ut: &mut String, tagg: &str, text: &str) {
    let _ = writeln!(ut, "<{tagg}>{}</{tagg}>", t(text));
}

fn varna(ut: &mut String, text: &str) {
    let _ = writeln!(ut, "<p class=\"v\">{}</p>", t(text));
}

fn sammanfattning(ut: &mut String, resultat: &Sammanfattning, s: Sprak) {
    let lika = resultat.ser_likadana_ut;
    stycke(
        ut,
        "p",
        &skriv!(s, "Ser likadana ut: {lika}", "Look the same: {lika}"),
    );
    sidsumma(ut, Sida::A, &resultat.a, s);
    sidsumma(ut, Sida::B, &resultat.b, s);
    for samling in &resultat.samlingar {
        varna(ut, samling.text.pa(s));
    }
    for kategori in KATEGORIER {
        let rader: Vec<&Rad> = resultat
            .rader
            .iter()
            .filter(|r| r.kategori == kategori)
            .collect();
        if rader.is_empty() {
            continue;
        }
        stycke(
            ut,
            "h3",
            &format!("{}: {}", kategorinamn(kategori, s), rader.len()),
        );
        let _ = writeln!(
            ut,
            "<table><tr><th>{}</th><th>{}</th><th>{}</th></tr>",
            s.valj("Bedömning", "Assessment"),
            rubrik(Sida::A, s),
            rubrik(Sida::B, s)
        );
        for rad in rader {
            ut.push_str("<tr><td>");
            if let Some(vad) = &rad.vad {
                ut.push_str(&t(vad.pa(s)));
            }
            for varning in &rad.varningar {
                let _ = write!(ut, "<div class=\"v\">{}</div>", t(varning.pa(s)));
            }
            if let Some(forslag) = &rad.forslag {
                let _ = write!(ut, "<div class=\"f\">{}</div>", t(forslag.pa(s)));
            }
            ut.push_str("</td>");
            for version in [&rad.a, &rad.b] {
                ut.push_str("<td>");
                if let Some(version) = version {
                    let _ = write!(
                        ut,
                        "{}<div class=\"s\">{}</div>",
                        t(&version.sokvag),
                        t(&uppgifter(version, s))
                    );
                }
                ut.push_str("</td>");
            }
            ut.push_str("</tr>\n");
        }
        ut.push_str("</table>\n");
    }
}

fn sidsumma(ut: &mut String, sida: Sida, summa: &Sidsumma, s: Sprak) {
    let namn = rubrik(sida, s);
    let dolda: u64 = summa.dolda.iter().map(|d| d.filer).sum();
    let mappar: u64 = summa.dolda.iter().map(|d| d.mappar).sum();
    let text = skriv!(
        s,
        "{namn}: {} filer, {} byte. {dolda} filer och {mappar} mappar dolda av filtret. \
         {} bortvalda mappar.",
        "{namn}: {} files, {} bytes. {dolda} files and {mappar} folders hidden by the filter. \
         {} deselected folders.",
        summa.antal,
        summa.storlek,
        summa.bortvalda
    );
    stycke(ut, "p", &text);
    if summa.antal_olasta > 0 {
        let text = skriv!(
            s,
            "{namn}: {} platser lästes inte.",
            "{namn}: {} places were not read.",
            summa.antal_olasta
        );
        varna(ut, &text);
        for olast in &summa.olasta {
            varna(ut, &format!("{}: {}", olast.sokvag, olast.orsak.pa(s)));
        }
    }
    if summa.antal_orimlig_tid > 0 {
        let text = skriv!(
            s,
            "{namn}: {} filer har ett ändringsdatum före 1980 eller i framtiden.",
            "{namn}: {} files have a modified date before 1980 or in the future.",
            summa.antal_orimlig_tid
        );
        varna(ut, &text);
    }
}

fn uppgifter(v: &Version, s: Sprak) -> String {
    let storlek = v
        .storlek
        .map(|byte| skriv!(s, "{byte} byte", "{byte} bytes"));
    [
        (
            s.valj("Fotodatum", "Date taken"),
            v.fotodatum.as_ref().map(|f| f.pa(s)),
        ),
        (s.valj("Ändrad", "Modified"), v.andrad.as_deref()),
        (s.valj("Storlek", "Size"), storlek.as_deref()),
        (s.valj("Mått", "Dimensions"), v.matt.as_deref()),
        (s.valj("Kamera", "Camera"), v.kamera.as_deref()),
    ]
    .iter()
    .filter_map(|(vad, varde)| Some(format!("{vad}: {}", varde.as_ref()?)))
    .collect::<Vec<_>>()
    .join("\n")
}

/// CSV med semikolon och UTF-8 med BOM, så att Excel med svenska inställningar
/// öppnar den rätt. Språket i appen ändrar inte Excels inställningar.
fn csv(svar: &Svar, s: Sprak) -> String {
    let mut ut = "\u{feff}".to_owned();
    let mut rubriker: Vec<String> = s
        .valj(
            [
                "Mappar",
                "Kategori",
                "Att granska",
                "Bedömning",
                "Varningar",
                "Förslag",
            ],
            [
                "Folders",
                "Category",
                "To review",
                "Assessment",
                "Warnings",
                "Suggestion",
            ],
        )
        .map(str::to_owned)
        .into();
    for sida in [Sida::A, Sida::B] {
        for falt in s.valj(
            [
                "fil",
                "storlek i byte",
                "ändrad",
                "fotodatum",
                "mått",
                "kamera",
            ],
            [
                "file",
                "size in bytes",
                "modified",
                "date taken",
                "dimensions",
                "camera",
            ],
        ) {
            rubriker.push(format!("{}: {falt}", rubrik(sida, s)));
        }
    }
    csv_rad(&mut ut, &rubriker);
    let (ja, nej) = s.valj(("ja", "nej"), ("yes", "no"));
    for (mappar, par) in svar.profil.par.iter().zip(&svar.par) {
        let mappar = mappnamn(mappar, s);
        let resultat = match &par.utfall {
            Utfall::Klar(resultat) => resultat,
            Utfall::GickInte(orsak) => {
                let vad = s.valj("Jämfördes inte", "Not compared").to_owned();
                csv_rad(
                    &mut ut,
                    &[mappar, vad, String::new(), orsak.pa(s).to_owned()],
                );
                continue;
            }
            Utfall::Avbruten => {
                csv_rad(
                    &mut ut,
                    &[mappar, s.valj("Avbröts", "Cancelled").to_owned()],
                );
                continue;
            }
        };
        for (sida, summa) in [(Sida::A, &resultat.a), (Sida::B, &resultat.b)] {
            for olast in &summa.olasta {
                let vad = format!(
                    "{}: {}: {}",
                    rubrik(sida, s),
                    olast.sokvag,
                    olast.orsak.pa(s)
                );
                let kategori = s.valj("Lästes inte", "Not read").to_owned();
                csv_rad(&mut ut, &[mappar.clone(), kategori, ja.to_owned(), vad]);
            }
        }
        for rad in &resultat.rader {
            let varningar: Vec<&str> = rad.varningar.iter().map(|v| v.pa(s)).collect();
            let text = |text: &Option<Text>| {
                text.as_ref()
                    .map(|t| t.pa(s).to_owned())
                    .unwrap_or_default()
            };
            let mut falt = vec![
                mappar.clone(),
                kategorinamn(rad.kategori, s).to_owned(),
                if rad.granska { ja } else { nej }.to_owned(),
                text(&rad.vad),
                varningar.join(" "),
                text(&rad.forslag),
            ];
            for version in [&rad.a, &rad.b] {
                match version {
                    None => falt.extend(std::iter::repeat_n(String::new(), 6)),
                    Some(v) => falt.extend([
                        v.sokvag.clone(),
                        v.storlek.map(|s| s.to_string()).unwrap_or_default(),
                        v.andrad.clone().unwrap_or_default(),
                        text(&v.fotodatum),
                        v.matt.clone().unwrap_or_default(),
                        v.kamera.clone().unwrap_or_default(),
                    ]),
                }
            }
            csv_rad(&mut ut, &falt);
        }
    }
    ut
}

fn csv_rad(ut: &mut String, falt: &[String]) {
    for (i, varde) in falt.iter().enumerate() {
        if i > 0 {
            ut.push(';');
        }
        ut.push('"');
        // Excel kör annars ett filnamn som börjar så här som en formel.
        if varde.starts_with(['=', '+', '-', '@', '\t', '\r']) {
            ut.push('\'');
        }
        ut.push_str(&varde.replace('"', "\"\""));
        ut.push('"');
    }
    ut.push_str("\r\n");
}
