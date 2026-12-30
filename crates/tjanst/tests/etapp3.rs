//! Etapp 3: det som behöver granskas beskrivs på svenska, viktigast först.

use std::collections::BTreeMap;
use std::path::Path;

use karna::text::Text;
use testdata::{
    med_fotodatum, nativ, tiff_raw, Testmapp, AR_2010, AR_2025, AR_2084, BILD_1, BILD_2,
};
use tjanst::korning::{kor, Styrning, Utfall};
use tjanst::lager::Lager;
use tjanst::profil::{Mapp, Mappar, Profil};

fn mapp(sokvag: &Path) -> Mapp {
    Mapp {
        sokvag: sokvag.display().to_string(),
        volym: None,
    }
}

#[test]
fn att_granska_forklaras() {
    let (app, a, b) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    // Testfall 1.
    let snc = &*nativ("2006\\2006-07-28_30\\SNC19385.JPG");
    a.skriv(snc, &med_fotodatum(BILD_1, "2000.01.01  00:00:00"), AR_2084);
    b.skriv(snc, &med_fotodatum(BILD_1, "2006:07:28 18:00:00"), AR_2025);
    // Olika innehåll, olika datum och en RAW-fil utan ExifTool.
    a.skriv("andrad.jpg", BILD_1, AR_2010);
    b.skriv("andrad.jpg", BILD_2, AR_2025);
    a.skriv("datum.jpg", BILD_1, AR_2010);
    b.skriv("datum.jpg", BILD_1, AR_2025);
    a.skriv("bild.nef", &tiff_raw("2006:07:28 18:00:00", b"1"), AR_2010);
    b.skriv("bild.nef", &tiff_raw("2006:07:28 18:00:00", b"22"), AR_2010);
    for i in 0..12 {
        a.skriv(&format!("Fest\\{i}.jpg"), BILD_1, AR_2010 + i);
    }

    let profil = Profil {
        namn: "Prov".to_owned(),
        par: vec![Mappar {
            a: mapp(a.rot()),
            b: mapp(b.rot()),
            urval: BTreeMap::new(),
        }],
        ..Profil::ny()
    };
    let lager = Lager::ny(app.rot().join("se.bildsynk.app"));
    let svar = kor(&profil, &[], &lager, None, &Styrning::default());
    let Utfall::Klar(s) = &svar[0].utfall else {
        panic!("{svar:?}");
    };

    assert_eq!((s.bara_datum, s.okand_bilddata), (1, 1));
    let granska: Vec<_> = s.rader.iter().filter(|r| r.granska).collect();
    assert_eq!(granska.len(), 3);
    let forst = granska[0];
    let (forst_a, forst_b) = (forst.a.as_ref().unwrap(), forst.b.as_ref().unwrap());
    assert_eq!(forst_a.sokvag, snc);
    assert_eq!(forst.bast, Some("b"));
    assert_eq!(
        forst.forslag.as_ref().unwrap(),
        &Text::ny(
            "Versionen i Mål är troligen bäst. Den har ett giltigt fotodatum, och det har inte \
             versionen i Källa. Datumet stämmer också med mappens namn.",
            "The version in Target is probably the best. It has a valid date taken, and the \
             version in Source does not. The date also matches the folder name."
        )
    );
    assert_eq!(
        forst.varningar,
        [
            Text::ny(
                "Bara bilden i Mål har ett giltigt fotodatum.",
                "Only the picture in Target has a valid date taken."
            ),
            Text::ny(
                "Fotodatumet i Källa är ogiltigt: \"2000.01.01  00:00:00\".",
                "The date taken in Source is invalid: \"2000.01.01  00:00:00\"."
            ),
            Text::ny(
                "Ändringsdatumet i Källa ligger i framtiden.",
                "The modified date in Source is in the future."
            ),
        ]
    );
    assert_eq!(forst_b.fotodatum, Some(Text::lika("2006-07-28 18:00:00")));
    assert!(forst_a.andrad.as_ref().unwrap().starts_with("208"));

    let vad: Vec<_> = granska[1..]
        .iter()
        .map(|r| {
            (
                &*r.a.as_ref().unwrap().sokvag,
                r.forslag.as_ref().map(|f| &*f.sv),
            )
        })
        .collect();
    assert_eq!(
        vad,
        [
            (
                "andrad.jpg",
                Some("Kan inte avgöras. Bilderna är olika. Titta på båda.")
            ),
            (
                "bild.nef",
                Some("Kan inte avgöras. Det gick inte att jämföra själva bilderna.")
            ),
        ]
    );
    assert!(svar[0].varningar[0].sv.contains("ExifTool saknas"));

    let [samling] = &s.samlingar[..] else {
        panic!("{:?}", s.samlingar);
    };
    assert_eq!((samling.antal, samling.b), (12, false));
    assert!(samling.mappen_saknas && samling.storlek > 0);
    assert_eq!(
        samling.text,
        Text::ny(
            "Mappen Fest med 12 filer finns bara i Källa. \
             Den kan vara ny, eller ha raderats i Mål.",
            "The folder Fest with 12 files is only in Source. \
             It may be new, or may have been deleted from Target."
        )
    );
    assert_eq!(s.a.orimlig_tid, [snc]);
    assert_eq!(s.b.antal_orimlig_tid, 0);
}
