//! Bilder som måste avkodas innan fönstret kan visa dem.

use std::path::Path;

use karna::bild::visningsbild;
use testdata::{
    tiff_farger, Testmapp, AR_2010, BILD_1, FILM_AVI, FILM_MOV, FILM_STAENDE, PROFIL_UTBYTT,
};

const ROTT: [u8; 3] = [255, 0, 0];
const GRONT: [u8; 3] = [0, 255, 0];
const BLATT: [u8; 3] = [0, 0, 255];
const VITT: [u8; 3] = [255; 3];

fn visa(namn: &str, data: &[u8], hojd: u32) -> Option<Vec<u8>> {
    let mapp = Testmapp::ny();
    mapp.skriv(namn, data, AR_2010);
    let fore = mapp.avbild();
    let bild = visningsbild(&mapp.kalla(), Path::new(namn), hojd, None).unwrap();
    assert!(fore == mapp.avbild(), "testmappen har ändrats");
    bild
}

/// Måtten, och färgen mitt i varje fjärdedel: överst och sedan underst.
fn farger(bmp: &[u8]) -> ((u32, u32), [[u8; 3]; 4]) {
    assert!(bmp.starts_with(b"BM"), "inte en BMP");
    let tal = |i: usize| i32::from_le_bytes(bmp[i..i + 4].try_into().unwrap());
    let (b, h) = (tal(18) as usize, tal(22).unsigned_abs() as usize);
    assert!(tal(22) < 0, "den översta raden ska komma först");
    let rad = (b * 3).next_multiple_of(4);
    let punkt = |x: usize, y: usize| {
        let i = 54 + y * rad + x * 3;
        [bmp[i + 2], bmp[i + 1], bmp[i]]
    };
    let farger = [(1, 1), (3, 1), (1, 3), (3, 3)].map(|(x, y)| punkt(b * x / 4, h * y / 4));
    ((b as u32, h as u32), farger)
}

#[track_caller]
fn kontrollera(bmp: Option<Vec<u8>>, matt: (u32, u32), vantade: [[u8; 3]; 4]) {
    kontrollera_inom(40, bmp, matt, vantade);
}

/// En film utan uppgift om färgrymd tolkas olika. macOS räknar med den äldre
/// tv-standarden, där grönt blir något gulare.
#[track_caller]
fn kontrollera_film(bmp: Option<Vec<u8>>, matt: (u32, u32), vantade: [[u8; 3]; 4]) {
    let avvikelse = if cfg!(target_os = "macos") { 70 } else { 40 };
    kontrollera_inom(avvikelse, bmp, matt, vantade);
}

#[track_caller]
fn kontrollera_inom(avvikelse: u8, bmp: Option<Vec<u8>>, matt: (u32, u32), vantade: [[u8; 3]; 4]) {
    let (fick_matt, fick) = farger(&bmp.expect("ingen bild"));
    let nara = |a: u8, b: u8| a.abs_diff(b) <= avvikelse;
    let lika = fick
        .iter()
        .flatten()
        .zip(vantade.iter().flatten())
        .all(|(&a, &b)| nara(a, b));
    assert!(lika && fick_matt == matt, "{fick_matt:?} {fick:?}");
}

/// Wine kan inte räkna om färger, 16 bitar eller film. Det provas hos GitHub.
fn riktigt_system() -> bool {
    cfg!(target_os = "macos") || std::env::var_os("GITHUB_ACTIONS").is_some()
}

#[test]
fn tiff_med_8_och_16_bitar_visas() {
    // Wine klarar bara den första.
    for bitar in [8, 16]
        .into_iter()
        .take(if riktigt_system() { 2 } else { 1 })
    {
        let tiff = tiff_farger(bitar, 1, &[]);
        let vantade = [ROTT, GRONT, BLATT, VITT];
        kontrollera(visa("a.tif", &tiff, 900), (160, 120), vantade);
        kontrollera(visa("a.TIFF", &tiff, 60), (80, 60), vantade);
    }
}

#[test]
fn tiff_vrids_ratt() {
    let vriden = visa("a.tif", &tiff_farger(8, 6, &[]), 900);
    kontrollera(vriden, (120, 160), [BLATT, ROTT, VITT, GRONT]);
    let at_vanster = visa("a.tif", &tiff_farger(8, 8, &[]), 900);
    kontrollera(at_vanster, (120, 160), [GRONT, VITT, ROTT, BLATT]);
    let upp_och_ner = visa("a.tif", &tiff_farger(8, 3, &[]), 900);
    kontrollera(upp_och_ner, (160, 120), [VITT, BLATT, GRONT, ROTT]);
}

#[test]
fn tiff_visas_med_sin_egen_fargrymd() {
    if !riktigt_system() {
        return;
    }
    for bitar in [8, 16] {
        let bild = visa("a.tif", &tiff_farger(bitar, 1, PROFIL_UTBYTT), 900);
        kontrollera(bild, (160, 120), [GRONT, ROTT, BLATT, VITT]);
    }
}

#[test]
fn en_ruta_ur_filmen_visas() {
    if !riktigt_system() {
        return;
    }
    let vantade = [ROTT, GRONT, BLATT, VITT];
    kontrollera_film(visa("a.MOV", FILM_MOV, 900), (160, 120), vantade);
    kontrollera_film(visa("a.mp4", FILM_MOV, 60), (80, 60), vantade);
    // macOS avkodar inte AVI. Där visas filmens första bild som den är.
    if cfg!(windows) {
        kontrollera_film(visa("a.avi", FILM_AVI, 900), (160, 120), vantade);
    }
    let staende = visa("a.mov", FILM_STAENDE, 900);
    kontrollera_film(staende, (120, 160), [BLATT, ROTT, VITT, GRONT]);
}

#[test]
fn film_med_jpeg_visas_utan_avkodare() {
    let bild = visa("a.avi", FILM_AVI, 900).unwrap();
    assert!(bild.starts_with(b"\xFF\xD8\xFF") || bild.starts_with(b"BM"));
}

#[test]
fn trasiga_filer_ger_ingen_bild() {
    for namn in ["a.tif", "a.mov", "a.avi", "a.heic", "a.nef", "a.jpg"] {
        assert_eq!(visa(namn, b"skrap", 900), None, "{namn}");
        assert_eq!(visa(namn, b"", 900), None, "{namn}");
    }
    visa("a.tif", &tiff_farger(16, 1, &[])[..200], 900);
    visa("a.mov", &FILM_MOV[..FILM_MOV.len() / 2], 900);
}

#[test]
fn filens_innehall_avgor_och_inte_namnet() {
    assert_eq!(visa("a.tif", BILD_1, 900).as_deref(), Some(BILD_1));
    assert_eq!(visa("a.txt", BILD_1, 900), None);
}
