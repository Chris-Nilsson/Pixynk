//! Testfall 2–11: jämförelsens grundfall med påhittade mappar.
//!
//! Testfall 1 och RAW-delen av testfall 5 finns i `bedomning.rs`.

use std::path::{Path, PathBuf};

use karna::compare::{jamfor, Avbrott, Forlopp, Jamford, Resultat, Sida, Skillnad, Villkor};
use karna::filter::Filter;
use karna::kalla::{Diskkalla, Kalla, Overlapp, Tid};
use karna::scan::{Fil, Orsak};
use karna::urval::Urval;
use testdata::{
    med_fotodatum, Minneskalla, Storning, Testmapp, AR_2010, AR_2025, AR_2084, BILD_1, BILD_2,
};

fn villkor<'a>(filter: &'a Filter, urval: &'a Urval) -> Villkor<'a> {
    Villkor {
        filter,
        urval,
        radata: None,
        nu: Tid(u64::MAX),
        olika_diskar: true,
        minne: None,
        misstankt: None,
    }
}

fn kor(a: &dyn Kalla, b: &dyn Kalla) -> Resultat {
    jamfor(
        a,
        b,
        &villkor(&Filter::default(), &Urval::default()),
        &|_| true,
    )
    .unwrap()
}

/// Jämför två testmappar. Testfall 11: mapparna är oförändrade efteråt.
fn jamfor_mappar(a: &Testmapp, b: &Testmapp) -> Resultat {
    let fore = (a.avbild(), b.avbild());
    let resultat = kor(&a.kalla(), &b.kalla());
    assert!(fore == (a.avbild(), b.avbild()), "testmapparna har ändrats");
    resultat
}

fn enda_skillnad(resultat: &Resultat) -> &Skillnad {
    inget_ensamt(resultat);
    let [Jamford { skillnad, .. }] = &resultat.skillnader[..] else {
        panic!("{:?}", resultat.skillnader);
    };
    skillnad
}

fn inget_ensamt(resultat: &Resultat) {
    assert_eq!(resultat.bara_pa_a, []);
    assert_eq!(resultat.bara_pa_b, []);
}

fn sokvagar(filer: &[Fil]) -> Vec<&Path> {
    filer.iter().map(|f| f.sokvag.as_path()).collect()
}

#[test]
fn lika_filer_visas_bara_som_antal() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("2010/bild.jpg", BILD_1, AR_2010);
    b.skriv("2010/bild.jpg", BILD_1, AR_2010);
    let r = jamfor_mappar(&a, &b);
    inget_ensamt(&r);
    assert_eq!(r.ser_likadana_ut.len(), 1);
    assert_eq!(r.skillnader, []);
    assert_eq!((r.a.antal, r.a.storlek), (1, BILD_1.len() as u64));
}

#[test]
fn bara_pa_en_sida() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("ny.jpg", BILD_1, AR_2010);
    b.skriv("annan.jpg", BILD_2, AR_2025);
    let r = jamfor_mappar(&a, &b);
    assert_eq!(sokvagar(&r.bara_pa_a), [Path::new("ny.jpg")]);
    assert_eq!(sokvagar(&r.bara_pa_b), [Path::new("annan.jpg")]);
}

#[test]
fn testfall_2_en_fil_jamfors_bara_pa_sin_egen_plats() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    // En mapp med ett annat namn, en fil i en annan mapp och en omdöpt fil.
    a.skriv("Fest/Maskarader/1.jpg", BILD_1, AR_2010);
    b.skriv("Fest/Maskerader/1.jpg", BILD_1, AR_2010);
    for t in [&a, &b] {
        t.skriv("X/kvar.jpg", BILD_2, AR_2025);
        t.skriv("Y/kvar.jpg", BILD_2, AR_2025);
    }
    a.skriv("X/samma.jpg", BILD_1, AR_2010);
    b.skriv("Y/samma.jpg", BILD_1, AR_2010);
    a.skriv("X/gammalt.nef", b"samma innehall", AR_2010);
    b.skriv("X/nytt.nef", b"samma innehall", AR_2010);
    let r = jamfor_mappar(&a, &b);
    let platser = |filer: &[Fil]| {
        sokvagar(filer)
            .iter()
            .map(|p| p.display().to_string().replace('/', "\\"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        platser(&r.bara_pa_a),
        [r"Fest\Maskarader\1.jpg", r"X\gammalt.nef", r"X\samma.jpg"]
    );
    assert_eq!(
        platser(&r.bara_pa_b),
        [r"Fest\Maskerader\1.jpg", r"X\nytt.nef", r"Y\samma.jpg"]
    );
    assert_eq!((r.ser_likadana_ut.len(), r.skillnader.len()), (2, 0));
    // Mappar med filer syns genom filerna.
    assert_eq!((r.tomma_pa_a.len(), r.tomma_pa_b.len()), (0, 0));
    assert_eq!(r.mappar.bada, ["fest", "x", "y"]);
    assert!(r.mappar.bara_pa_a.iter().eq([r"fest\maskarader"]));
    assert!(r.mappar.bara_pa_b.iter().eq([r"fest\maskerader"]));
}

#[test]
fn tomma_mappar_som_saknas_pa_en_sida_visas() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    for mapp in [
        "Höst",
        "Familj/Jul/2010",
        "Finns",
        "Finns 2",
        "Bortvald",
        "@eaDir",
    ] {
        a.mapp(mapp);
    }
    // Bara en dold fil. Mappen ser tom ut, men saknas ändå i B.
    a.skriv("Mac/._bild.jpg", b"x", AR_2010);
    a.skriv("Med fil/Tom bredvid/x.jpg", BILD_1, AR_2010);
    a.mapp("Med fil/Tom");
    b.mapp("finns");
    b.mapp("Finns 2/Ny");
    let r = kor_urval(&a, &b, &[("bortvald", false)]);
    let platser = |mappar: &[PathBuf]| {
        mappar
            .iter()
            .map(|p| p.display().to_string().replace('/', "\\"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        platser(&r.tomma_pa_a),
        [r"Familj\Jul\2010", "Höst", "Mac", r"Med fil\Tom"]
    );
    assert_eq!(platser(&r.tomma_pa_b), [r"Finns 2\Ny"]);
    assert_eq!(r.mappar.bada, ["finns", "finns 2"]);
    assert_eq!(r.bara_pa_a.len(), 1);

    // En mapp som inte gick att läsa på den ena sidan saknas inte där.
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.mapp("last/djup");
    b.mapp("last/djup");
    let kalla_b = b.kalla();
    let r = kor(&a.kalla(), &Storning::olaslig(&kalla_b, "last"));
    assert_eq!((r.tomma_pa_a.len(), r.tomma_pa_b.len()), (0, 0));
}

#[test]
fn testfall_3_bara_datum_skiljer() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("IMG_4909.JPG", BILD_1, AR_2010);
    b.skriv("IMG_4909.JPG", BILD_1, AR_2025);
    let r = jamfor_mappar(&a, &b);
    assert_eq!(enda_skillnad(&r), &Skillnad::BaraDatum { en_timme: false });
}

#[test]
fn testfall_3_tva_sekunder_och_en_timme() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("tva sekunder.jpg", BILD_1, AR_2010);
    b.skriv("tva sekunder.jpg", BILD_1, AR_2010 + 2);
    a.skriv("timme.jpg", BILD_1, AR_2010);
    b.skriv("timme.jpg", BILD_1, AR_2010 + 3600);
    let r = jamfor_mappar(&a, &b);
    assert_eq!(r.ser_likadana_ut.len(), 1);
    assert_eq!(enda_skillnad(&r), &Skillnad::BaraDatum { en_timme: true });
}

#[test]
fn testfall_4_samma_storlek_olika_innehall() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    let mut andrad = BILD_1.to_vec();
    let sist = andrad.len() - 10;
    andrad[sist] = if andrad[sist] == 1 { 2 } else { 1 };
    a.skriv("bild.jpg", BILD_1, AR_2010);
    b.skriv("bild.jpg", &andrad, AR_2025);
    let r = jamfor_mappar(&a, &b);
    assert_eq!(enda_skillnad(&r), &Skillnad::Innehall { trasig: vec![] });
}

#[test]
fn testfall_5_bara_bildinformation_skiljer() {
    let ogiltigt = med_fotodatum(BILD_1, "2000.01.01  00:00:00");
    let giltigt = med_fotodatum(BILD_1, "2006:07:28 18:00:00");
    for (data_a, data_b) in [(&ogiltigt[..], &giltigt[..]), (BILD_1, &giltigt[..])] {
        let (a, b) = (Testmapp::ny(), Testmapp::ny());
        a.skriv("SNC19385.JPG", data_a, AR_2084);
        b.skriv("SNC19385.JPG", data_b, AR_2025);
        let r = jamfor_mappar(&a, &b);
        assert_eq!(enda_skillnad(&r), &Skillnad::BaraBildinformation);
    }
}

#[test]
fn testfall_5_olika_bilder_med_samma_bildinformation() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv(
        "1.jpg",
        &med_fotodatum(BILD_1, "2006:07:28 18:00:00"),
        AR_2010,
    );
    b.skriv(
        "1.jpg",
        &med_fotodatum(BILD_2, "2006:07:28 18:00:00"),
        AR_2025,
    );
    let r = jamfor_mappar(&a, &b);
    assert_eq!(enda_skillnad(&r), &Skillnad::Innehall { trasig: vec![] });
}

#[test]
fn testfall_6_skrapfiler_doljs_men_raknas() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv(".DS_Store", b"x", AR_2010)
        .skriv("._bild.jpg", b"x", AR_2010)
        .skriv("@eaDir/bild.jpg/liten.jpg", b"x", AR_2010)
        .skriv("@eaDir/annan.jpg", b"x", AR_2010);
    b.skriv("[Originals]/bild.jpg", BILD_1, AR_2010);
    let r = jamfor_mappar(&a, &b);
    assert_eq!(r.bara_pa_a, []);
    assert_eq!(r.bara_pa_b.len(), 1);
    let dolda: Vec<_> =
        r.a.dolda
            .iter()
            .map(|(m, d)| (m.as_str(), d.filer))
            .collect();
    assert_eq!(dolda, [(".DS_Store", 1), ("._*", 1), ("@eaDir", 2)]);
    assert_eq!(r.a.antal, 0);
    let apple = &r.a.dolda["._*"].namn;
    assert_eq!(apple, &[std::path::PathBuf::from("._bild.jpg")]);
    assert_eq!(r.a.dolda["@eaDir"].namn.len(), 2);
}

#[test]
fn testfall_7_xmp_visas() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.xmp", b"<betyg>3</betyg>", AR_2010);
    b.skriv("bild.xmp", b"<betyg>5</betyg>", AR_2025);
    let r = jamfor_mappar(&a, &b);
    assert_eq!(enda_skillnad(&r), &Skillnad::Innehall { trasig: vec![] });
}

#[test]
fn testfall_8_frankopplad_sida_avbryter_alltid() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    for i in 0..6 {
        a.skriv(&format!("{i}/bild.jpg"), BILD_1, AR_2010);
        b.skriv(&format!("{i}/bild.jpg"), BILD_1, AR_2025);
    }
    let (kalla_a, kalla_b) = (a.kalla(), b.kalla());
    let hel = Storning::borta_efter(&kalla_b, usize::MAX);
    kor(&kalla_a, &hel);
    // Sidan kan försvinna när som helst: under läsningen, medan filer
    // jämförs eller precis innan resultatet är klart.
    for efter in 0..=hel.lasningar() {
        let borta = Storning::borta_efter(&kalla_b, efter);
        let svar = jamfor(
            &kalla_a,
            &borta,
            &villkor(&Filter::default(), &Urval::default()),
            &|_| true,
        );
        let Err(Avbrott::SidanBorta { sida, orsak }) = svar else {
            panic!("avbröts inte efter {efter} läsningar");
        };
        assert_eq!(sida, Sida::B);
        assert_eq!(orsak.0.sv, "Enheten är inte ansluten");
    }
}

#[test]
fn testfall_8_olasbar_undermapp_ger_okanda_filer() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    for t in [&a, &b] {
        t.skriv("last/djup/bild.jpg", BILD_1, AR_2010);
        t.skriv("oppen/bild.jpg", BILD_1, AR_2010);
    }
    let kalla_b = b.kalla();
    let r = kor(&a.kalla(), &Storning::olaslig(&kalla_b, "last"));
    inget_ensamt(&r);
    assert_eq!(r.ser_likadana_ut.len(), 1);
    let [okand] = &r.okanda[..] else {
        panic!("{:?}", r.okanda);
    };
    assert_eq!(okand.finns_pa, Sida::A);
    assert_eq!(okand.olast.sokvag, PathBuf::from("last"));
    assert!(matches!(okand.olast.orsak, Orsak::Fel(_)));
    assert_eq!(r.b.olasta.len(), 1);
}

#[test]
fn testfall_8_mapp_som_saknas_fran_borjan() {
    let a = Testmapp::ny();
    assert!(Diskkalla::ny(&a.rot().join("finns inte")).is_err());
}

#[test]
fn testfall_9_nfc_och_nfd_ar_samma_fil() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("Bl\u{e5}b\u{e4}r/\u{f6}.jpg", BILD_1, AR_2010);
    b.skriv("Bla\u{30a}ba\u{308}r/o\u{308}.jpg", BILD_1, AR_2010);
    let r = jamfor_mappar(&a, &b);
    inget_ensamt(&r);
    assert_eq!(r.ser_likadana_ut.len(), 1);
}

#[test]
fn testfall_10_trasig_jpeg() {
    let avklippt = &BILD_1[..BILD_1.len() / 2];
    let skrap: Vec<u8> = (0..5000u32).map(|i| ((i * 7919) >> 3) as u8).collect();
    let konstig = [0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF, 0x00];
    for trasig in [avklippt, b"", &skrap, &konstig, b"\xFF\xD8\xFF\xD9"] {
        let (a, b) = (Testmapp::ny(), Testmapp::ny());
        a.skriv("bild.jpg", trasig, AR_2010);
        b.skriv("bild.jpg", BILD_1, AR_2025);
        let r = jamfor_mappar(&a, &b);
        let trasig = vec![Sida::A];
        assert_eq!(enda_skillnad(&r), &Skillnad::Innehall { trasig });
    }
}

#[test]
fn testfall_10_fil_som_inte_gar_att_oppna() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.jpg", BILD_1, AR_2010);
    b.skriv("bild.jpg", BILD_1, AR_2025);
    let kalla_b = b.kalla();
    let r = kor(&a.kalla(), &Storning::olaslig(&kalla_b, "bild.jpg"));
    assert!(matches!(
        enda_skillnad(&r),
        Skillnad::KundeInteLasas { sida: Sida::B, .. }
    ));
}

#[test]
fn skiftlage_skiljer_inte_filer_mellan_sidorna() {
    let a = Minneskalla::default().med("Mapp/BILD.JPG", BILD_1);
    let b = Minneskalla::default().med("mapp/bild.jpg", BILD_1);
    let r = kor(&a, &b);
    inget_ensamt(&r);
    assert_eq!(r.ser_likadana_ut.len(), 1);
}

#[test]
fn namn_som_krockar_paras_inte_ihop() {
    let a = Minneskalla::default().med("bild.jpg", BILD_1);
    let b = Minneskalla::default()
        .med("bild.jpg", BILD_1)
        .med("Bild.jpg", BILD_2);
    let r = kor(&a, &b);
    inget_ensamt(&r);
    assert_eq!(r.ser_likadana_ut.len(), 0);
    let [krock] = &r.krockar[..] else {
        panic!("{:?}", r.krockar);
    };
    assert_eq!((krock.a.len(), krock.b.len()), (1, 2));
}

#[test]
fn lang_sokvag_och_ar_2084() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    let lang = format!("{}/bild.jpg", vec!["n".repeat(60); 6].join("/"));
    a.skriv(&lang, BILD_1, AR_2084);
    b.skriv(&lang, BILD_1, AR_2010);
    let r = jamfor_mappar(&a, &b);
    assert_eq!(enda_skillnad(&r), &Skillnad::BaraDatum { en_timme: false });
    let [Jamford { par, .. }] = &r.skillnader[..] else {
        unreachable!()
    };
    assert!(par.a.sokvag.as_os_str().len() > 260);
    assert!(par.a.andrad > par.b.andrad);
}

#[test]
fn avbryt_fungerar_i_varje_steg() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.jpg", BILD_1, AR_2010);
    b.skriv("bild.jpg", BILD_1, AR_2025);
    let steg: [fn(Forlopp) -> bool; 2] = [
        |f| matches!(f, Forlopp::Laser { .. }),
        |f| matches!(f, Forlopp::Jamfor { .. }),
    ];
    for stopp in steg {
        let svar = jamfor(
            &a.kalla(),
            &b.kalla(),
            &villkor(&Filter::default(), &Urval::default()),
            &|f| !stopp(f),
        );
        assert!(matches!(svar, Err(Avbrott::Avbruten)));
    }
}

#[test]
fn overlappande_mappar_upptacks() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    let inre = Diskkalla::ny(&a.mapp("inre/djup")).unwrap();
    assert_eq!(a.kalla().overlapp(&a.kalla()), Overlapp::SammaMapp);
    assert_eq!(a.kalla().overlapp(&inre), Overlapp::Inuti);
    assert_eq!(inre.overlapp(&a.kalla()), Overlapp::Inuti);
    assert_eq!(a.kalla().overlapp(&b.kalla()), Overlapp::Inget);
}

fn kor_urval(a: &Testmapp, b: &Testmapp, regler: &[(&str, bool)]) -> Resultat {
    let regler = regler.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
    jamfor(
        &a.kalla(),
        &b.kalla(),
        &villkor(&Filter::default(), &Urval::ny(regler)),
        &|_| true,
    )
    .unwrap()
}

#[test]
fn bortvald_mapp_lases_inte() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("2010/kvar.jpg", BILD_1, AR_2010);
    a.skriv("Privat/bort.jpg", BILD_1, AR_2010);
    a.skriv("Privat/@eaDir/skrap", b"x", AR_2010);
    b.mapp("2010");
    let r = kor_urval(&a, &b, &[("privat", false)]);
    assert_eq!(sokvagar(&r.bara_pa_a), [Path::new("2010/kvar.jpg")]);
    assert_eq!((r.a.antal, r.a.bortvalda, r.b.bortvalda), (1, 1, 0));
    assert!(r.a.dolda.is_empty());
}

#[test]
fn vald_mapp_i_en_bortvald() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("rot.jpg", BILD_1, AR_2010);
    a.skriv("2010/bort.jpg", BILD_1, AR_2010);
    a.skriv("2010/Fest/kvar.jpg", BILD_2, AR_2010);
    let r = kor_urval(&a, &b, &[("", false), ("2010\\fest", true)]);
    assert_eq!(sokvagar(&r.bara_pa_a), [Path::new("2010/Fest/kvar.jpg")]);
}
