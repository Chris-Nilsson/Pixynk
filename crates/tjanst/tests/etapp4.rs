//! Etapp 4: hela resultatet, bilder att visa och rapporter.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use karna::exiftool::Exiftool;
use karna::text::Sprak;
use testdata::{nativ, raw_med_bild, Testmapp, AR_2010, AR_2025, BILD_1, BILD_2};
use tjanst::granskning::{Kategori, Rad};
use tjanst::korning::{kor, Plats, Styrning, Svar, Utfall};
use tjanst::lager::Lager;
use tjanst::profil::{Mapp, Mappar, Profil};
use tjanst::rapport::{exportera, Filformat};

fn jamfor(namn: &str, a: &Path, b: &Path) -> Svar {
    let app = Testmapp::ny();
    let mapp = |sokvag: &Path| Mapp {
        sokvag: sokvag.display().to_string(),
        volym: None,
    };
    let profil = Profil {
        namn: namn.to_owned(),
        par: vec![Mappar {
            a: mapp(a),
            b: mapp(b),
            urval: BTreeMap::new(),
        }],
        ..Profil::ny()
    };
    let lager = Lager::ny(app.rot().join("se.bildsynk.app"));
    let par = kor(&profil, &[], &lager, None, &Styrning::default());
    Svar { profil, par }
}

fn rader(svar: &Svar) -> &[Rad] {
    match &svar.par[0].utfall {
        Utfall::Klar(s) => &s.rader,
        annat => panic!("{annat:?}"),
    }
}

fn plats(svar: &Svar, namn: &str, b: bool) -> Plats {
    let rad = rader(svar)
        .iter()
        .position(|rad| {
            let version = if b { &rad.b } else { &rad.a };
            version.as_ref().is_some_and(|v| v.sokvag == namn)
        })
        .unwrap();
    Plats { par: 0, rad, b }
}

fn exiftool() -> Exiftool {
    let mapp = std::env::var_os("BILDSYNK_EXIFTOOL").expect("BILDSYNK_EXIFTOOL saknas");
    Exiftool::i(Path::new(&mapp)).expect("exiftool.exe saknas i BILDSYNK_EXIFTOOL")
}

#[test]
fn alla_filer_finns_med_i_ordning() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("olika.jpg", BILD_1, AR_2010);
    b.skriv("olika.jpg", BILD_2, AR_2025);
    a.skriv("datum.jpg", BILD_1, AR_2010);
    b.skriv("datum.jpg", BILD_1, AR_2025);
    a.skriv("lika.jpg", b"lika", AR_2010);
    b.skriv("lika.jpg", b"lika", AR_2010);
    a.skriv("gammalt namn.txt", b"flyttad", AR_2010);
    b.skriv("nytt namn.txt", b"flyttad", AR_2010);
    for i in 0..300 {
        a.skriv(&format!("Fest\\{i:03}.jpg"), BILD_1, AR_2010 + i);
    }
    b.skriv("ny.jpg", BILD_2, AR_2010);
    b.mapp("Tom");
    let svar = jamfor("Prov", a.rot(), b.rot());
    let rader = rader(&svar);
    let kategorier: Vec<_> = rader.iter().map(|r| r.kategori).collect();
    assert_eq!(kategorier[..2], [Kategori::Innehall, Kategori::Datum]);
    assert_eq!(kategorier[2..303], [Kategori::BaraPaA; 301]);
    assert_eq!(kategorier[303..], [Kategori::BaraPaB; 3]);
    // Den tomma mappen är med, men är ingen fil.
    let tom = rader.iter().find(|rad| rad.mapp).unwrap();
    assert_eq!(tom.b.as_ref().unwrap().sokvag, "Tom");
    assert_eq!(rader[2].a.as_ref().unwrap().sokvag, nativ("Fest\\000.jpg"));
    assert_eq!(rader.iter().filter(|r| r.granska).count(), 1);
    // Den interna platsen skickas aldrig till fönstret.
    let json = svar.json().unwrap();
    assert!(json.contains("Fest") && !json.contains("plats"));
}

#[test]
fn bilder_visas_utan_att_andras() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.jpg", BILD_1, AR_2010);
    b.skriv("bild.jpg", BILD_2, AR_2010);
    a.skriv("bild.nef", &raw_med_bild(BILD_1), AR_2010);
    a.skriv("text.txt", b"text", AR_2010);
    a.skriv("trasig.nef", b"skrap", AR_2010);
    a.skriv("borta.jpg", BILD_1, AR_2010);
    let svar = jamfor("Prov", a.rot(), b.rot());
    a.ta_bort("borta.jpg");
    let fore = (a.avbild(), b.avbild());

    let exiftool = exiftool();
    let bild = |namn: &str, b| svar.bild(plats(&svar, namn, b), 900, Some(&exiftool));
    assert_eq!(bild("bild.jpg", false).unwrap(), BILD_1);
    assert_eq!(bild("bild.jpg", true).unwrap(), BILD_2);
    assert_eq!(bild("bild.nef", false).unwrap(), BILD_1);
    assert_eq!(bild("text.txt", false).unwrap(), b"");
    assert_eq!(bild("trasig.nef", false).unwrap(), b"");
    assert_eq!(bild("borta.jpg", false).unwrap_err().sv, "Hittades inte");
    assert_eq!(
        svar.bild(plats(&svar, "bild.nef", false), 900, None)
            .unwrap(),
        b""
    );

    for fel in [
        Plats {
            par: 0,
            rad: 999,
            b: false,
        },
        Plats {
            par: 1,
            rad: 0,
            b: false,
        },
    ] {
        assert!(svar.bild(fel, 900, None).is_err());
        assert!(svar.visa_i_utforskaren(fel).is_err());
    }
    assert!(fore == (a.avbild(), b.avbild()), "testmapparna har ändrats");
}

/// Större än rören mellan programmen åt båda hållen.
#[test]
fn stor_bild_ur_raw_hanger_inte() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    let mut stor = BILD_1.to_vec();
    stor.resize(6_000_000, 0);
    let mut raw = raw_med_bild(&stor);
    raw.resize(12_000_000, 0);
    a.skriv("bild.nef", &raw, AR_2010);
    let svar = jamfor("Prov", a.rot(), b.rot());
    let bild = svar
        .bild(plats(&svar, "bild.nef", false), 900, Some(&exiftool()))
        .unwrap();
    assert!(bild.starts_with(BILD_1));
}

#[test]
fn rapporten_sparas_aldrig_i_en_jamford_mapp() {
    let (a, b, ut) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv("inre\\bild.jpg", BILD_1, AR_2010);
    b.skriv("bild.jpg", BILD_2, AR_2010);
    let svar = jamfor("Resor: 2010/åäö", a.rot(), b.rot());
    let fore = (a.avbild(), b.avbild());
    for mapp in [a.rot(), b.rot(), &a.rot().join("inre")] {
        for format in [Filformat::Html, Filformat::Csv] {
            let fel = exportera(&svar, &mapp.display().to_string(), format, Sprak::Sv).unwrap_err();
            assert!(fel.sv.contains("ingår i jämförelsen"), "{fel:?}");
        }
    }
    assert!(fore == (a.avbild(), b.avbild()), "testmapparna har ändrats");

    let mal = ut.rot().display().to_string();
    let fil = exportera(&svar, &mal, Filformat::Html, Sprak::Sv).unwrap();
    let namn = fil.file_name().unwrap().to_str().unwrap();
    assert!(namn.starts_with("Pixynk Resor 2010åäö 20"), "{namn}");
    assert_eq!(fil.canonicalize().unwrap().parent(), Some(ut.rot()));
    assert!(fs::read_to_string(&fil)
        .unwrap()
        .contains(&nativ("inre\\bild.jpg")));
}

#[test]
fn en_mapp_som_inte_kunde_jamforas_skyddas_anda() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    let sen = b.rot().join("sen");
    let svar = jamfor("Prov", a.rot(), &sen);
    assert!(matches!(svar.par[0].utfall, Utfall::GickInte(_)));
    b.mapp("sen");
    for mapp in [a.rot(), &sen] {
        assert!(exportera(
            &svar,
            &mapp.display().to_string(),
            Filformat::Csv,
            Sprak::Sv
        )
        .is_err());
    }
}

#[test]
fn text_i_rapporten_kan_inte_bli_kod() {
    let (a, b, ut) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv("=1+1;&'.txt", b"x", AR_2010);
    let svar = jamfor("<script>", a.rot(), b.rot());
    let mal = ut.rot().display().to_string();
    let html =
        fs::read_to_string(exportera(&svar, &mal, Filformat::Html, Sprak::Sv).unwrap()).unwrap();
    assert!(!html.contains("<script") && html.contains("&lt;script&gt;"));
    assert!(html.contains("=1+1;&amp;&#39;.txt"));
    let csv =
        fs::read_to_string(exportera(&svar, &mal, Filformat::Csv, Sprak::Sv).unwrap()).unwrap();
    assert!(csv.starts_with('\u{feff}') && csv.contains("\"'=1+1;&'.txt\""));
    assert!(csv.contains("\"Bara i Källa\";\"nej\""));
}

#[test]
fn rapporten_kan_skrivas_pa_engelska() {
    let (a, b, ut) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.jpg", BILD_1, AR_2010);
    b.skriv("bild.jpg", BILD_2, AR_2010);
    a.skriv("ensam.jpg", BILD_1, AR_2025);
    let svar = jamfor("", a.rot(), b.rot());
    let mal = ut.rot().display().to_string();
    let las = |format, sprak| {
        let fil = exportera(&svar, &mal, format, sprak).unwrap();
        fs::read_to_string(fil).unwrap()
    };
    let html = las(Filformat::Html, Sprak::En);
    assert!(html.contains("<html lang=\"en\">") && html.contains(karna::VERSION));
    assert!(html.contains("The content differs.") && html.contains("Only in Source: 1"));
    let csv = las(Filformat::Csv, Sprak::En);
    assert!(csv.contains("\"Source: file\"") && csv.contains("\"Only in Source\";\"no\""));
    for text in [html, csv] {
        assert!(!text.contains(['å', 'ä', 'ö']), "{text}");
    }
}
