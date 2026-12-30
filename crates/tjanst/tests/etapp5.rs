//! Etapp 5: hela arkivet. En lång jämförelse ska kunna fortsätta.

use std::fs;
use std::path::Path;

use testdata::{Testmapp, AR_2010, AR_2025, AR_2084, BILD_1};
use tjanst::korning::{kor, Parresultat, Styrning, Utfall};
use tjanst::lager::Lager;
use tjanst::profil::{Mapp, Mappar, Profil};

fn par(a: &Path, b: &Path) -> Mappar {
    let mapp = |sokvag: &Path| Mapp {
        sokvag: sokvag.display().to_string(),
        volym: None,
    };
    Mappar {
        a: mapp(a),
        b: mapp(b),
        urval: [].into(),
    }
}

fn jamfor(lager: &Lager, par: Vec<Mappar>) -> Vec<Parresultat> {
    let profil = Profil {
        par,
        ..Profil::ny()
    };
    kor(&profil, &[], lager, None, &Styrning::default())
}

fn bara_datum(svar: &[Parresultat]) -> usize {
    match &svar[0].utfall {
        Utfall::Klar(s) => s.bara_datum,
        annat => panic!("{annat:?}"),
    }
}

#[test]
fn en_avbruten_jamforelse_fortsatter_dar_den_slutade() {
    let (app, a, b) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    for i in 0..3 {
        a.skriv(&format!("å{i}.jpg"), BILD_1, AR_2010);
        b.skriv(&format!("å{i}.jpg"), BILD_1, AR_2025);
    }
    let fore = (a.avbild(), b.avbild());
    let egen = app.rot().join("se.bildsynk.app");
    let lager = Lager::ny(egen.clone());
    let fil = egen.join("paborjad.txt");
    let hel = || vec![par(a.rot(), b.rot())];
    let mut med_fel = hel();
    med_fel.push(par(&a.rot().join("finns inte"), b.rot()));

    // Det andra paret går inte att läsa, så jämförelsen är inte klar.
    let svar = jamfor(&lager, med_fel);
    assert_eq!(bara_datum(&svar), 3);
    let text = fs::read_to_string(&fil).unwrap();
    assert_eq!(text.lines().filter(|rad| rad.ends_with("\t.")).count(), 6);

    // Summorna används: byts en ut verkar just den filen skilja sig. En rad
    // som inte blev klar räknas inte.
    let rad = text.lines().find(|rad| !rad.is_empty()).unwrap();
    let bytt = text.replace(rad, &format!("{}{}", "00", &rad[2..]));
    let bytt = format!("{bytt}ab\t1");
    let nu = AR_2084; // Nyare än sju dagar.
    app.skriv("se.bildsynk.app\\paborjad.txt", bytt.as_bytes(), nu);
    let svar = jamfor(&lager, hel());
    assert_eq!(bara_datum(&svar), 2);

    // Den blev klar, så nästa läser allt på nytt.
    assert!(!fil.exists());
    assert_eq!(bara_datum(&jamfor(&lager, hel())), 3);
    assert!(!fil.exists());
    assert!(fore == (a.avbild(), b.avbild()));
}

#[test]
fn samma_bild_i_en_annan_mapp_ar_en_skillnad() {
    let (app, a, b) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv("gammal\\bild.jpg", BILD_1, AR_2010);
    b.skriv("ny\\bild.jpg", BILD_1, AR_2010);
    b.mapp("Tom");
    a.skriv("bara i a.jpg", BILD_1, AR_2025);
    a.skriv("datum.jpg", BILD_1, AR_2010);
    b.skriv("datum.jpg", BILD_1, AR_2025);
    let lager = Lager::ny(app.rot().join("se.bildsynk.app"));
    let svar = jamfor(&lager, vec![par(a.rot(), b.rot())]);
    let Utfall::Klar(s) = &svar[0].utfall else {
        panic!("{:?}", svar[0].utfall);
    };
    assert_eq!((s.bara_pa_a, s.bara_pa_b), (2, 1));
    // Tomma mappar räknas för sig. Mapparna med bilderna är inte tomma.
    assert_eq!((s.tomma_pa_a, s.tomma_pa_b), (0, 1));
}
