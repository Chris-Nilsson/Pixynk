//! Planen: det användaren har markerat, och bara det.

use std::collections::BTreeMap;
use std::path::Path;

use karna::plan::Till;
use testdata::{nativ, Testmapp, AR_2010, AR_2025, BILD_1, BILD_2};
use tjanst::granskning::Kategori;
use tjanst::korning::{kor, Plats, Styrning, Svar, Utfall};
use tjanst::lager::{Lager, Sida};
use tjanst::planering::{plan, tillaten_flytt, tillaten_plan, Val};
use tjanst::profil::{Mapp, Mappar, Profil};

fn jamfor(a: &Path, b: &Path) -> Svar {
    let app = Testmapp::ny();
    let mapp = |sokvag: &Path| Mapp {
        sokvag: sokvag.display().to_string(),
        volym: None,
    };
    let profil = Profil {
        namn: "Prov".to_owned(),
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

fn val(svar: &Svar, namn: &str, till: Till) -> Val {
    let Utfall::Klar(s) = &svar.par[0].utfall else {
        panic!("{:?}", svar.par[0].utfall);
    };
    let rad = s
        .rader
        .iter()
        .position(|rad| {
            let version = rad.a.as_ref().or(rad.b.as_ref());
            version.is_some_and(|v| v.sokvag == namn)
        })
        .unwrap();
    Val { rad, till }
}

#[test]
fn planen_beskriver_filerna_som_de_jamfordes() {
    let (a, b, ut) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv(r"Öland\ny.jpg", BILD_1, AR_2010)
        .skriv("olika.jpg", BILD_1, AR_2010)
        .skriv("inte vald.jpg", b"xyz", AR_2010);
    b.skriv("olika.jpg", BILD_2, AR_2025)
        .skriv("bara mål.jpg", b"abc", AR_2010);
    let svar = jamfor(a.rot(), b.rot());
    let fore = (a.avbild(), b.avbild());
    let valda = [
        val(&svar, &nativ(r"Öland\ny.jpg"), Till::Malet),
        val(&svar, "olika.jpg", Till::Kallan),
        val(&svar, "bara mål.jpg", Till::Kallan),
    ];
    let lager = Lager::ny(ut.rot().join("se.bildsynk.app"));
    let mappar = &svar.profil.par[0];
    // Kopiering är av från början, och slås på för just de här mapparna.
    let nekad = tillaten_plan(&svar, &lager, 0, &valda).unwrap_err();
    assert!(nekad.sv.contains("avstängd"), "{}", nekad.sv);
    let mut ombytta = mappar.clone();
    std::mem::swap(&mut ombytta.a, &mut ombytta.b);
    lager.tillat_kopiering(&ombytta, true).unwrap();
    assert!(!lager.tillatet(mappar).kopiering && lager.tillatet(&ombytta).kopiering);
    lager.tillat_kopiering(mappar, true).unwrap();
    let (plan, planens) = tillaten_plan(&svar, &lager, 0, &valda).unwrap();
    assert_eq!((&planens.a, &planens.b), (&mappar.a, &mappar.b));
    // Nätverket kräver ett eget kryss för var och en av mapparna.
    assert_eq!(lager.tillatet(mappar).natverk, [false; 2]);
    lager.tillat_natverk(mappar, Sida::Mal, true).unwrap();
    assert_eq!(lager.tillatet(mappar).natverk, [false, true]);
    assert_eq!(lager.tillatet(&ombytta).natverk, [false; 2]);
    lager.tillat_kopiering(mappar, false).unwrap();
    lager.tillat_kopiering(mappar, true).unwrap();
    assert_eq!(lager.tillatet(mappar).natverk, [false; 2]);
    lager.tillat_kopiering(mappar, false).unwrap();
    assert!(!lager.tillatet(mappar).kopiering && lager.tillatet(&ombytta).kopiering);

    let [ny, olika, mal] = &plan.poster[..] else {
        panic!("{plan:?}");
    };
    assert_eq!(
        (&*ny.sokvag, ny.till),
        (&*nativ(r"Öland\ny.jpg"), Till::Malet)
    );
    assert_eq!((ny.fil.storlek, ny.ersatter), (BILD_1.len() as u64, None));
    let tid = |sekunder: u64| (sekunder + 11_644_473_600) * 10_000_000;
    assert_eq!(ny.fil.andrad, tid(AR_2010));
    // Till källan: målets fil kopieras och källans ersätts.
    assert_eq!(olika.fil.andrad, tid(AR_2025));
    assert_eq!(olika.ersatter.unwrap().andrad, tid(AR_2010));
    assert_eq!((mal.fil.storlek, mal.ersatter), (3, None));
    assert_eq!(plan.kalla.volym, a.kalla().volym());
    assert!(!plan.mal.sokvag.ends_with('\\') && !plan.mal.sokvag.starts_with('\\'));
    assert!(fore == (a.avbild(), b.avbild()), "testmapparna har ändrats");
}

#[test]
fn det_som_inte_kan_kopieras_nekas() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.jpg", BILD_1, AR_2010)
        .skriv("Stor.jpg", BILD_1, AR_2025)
        .skriv("kolon\u{FF1A}.jpg", BILD_2, AR_2010);
    b.skriv("stor.JPG", BILD_2, AR_2010);
    let svar = jamfor(a.rot(), b.rot());
    let nekas = |namn: &str, till: Till, orsak: &str| {
        let fel = plan(&svar, 0, &[val(&svar, namn, till)]).unwrap_err();
        assert!(fel.sv.contains(orsak), "{namn}: {}", fel.sv);
    };
    nekas("bild.jpg", Till::Kallan, "inte på den sidan");
    // Namn som bara skiljer i stora och små bokstäver ersätts som vanligt.
    let stor = plan(&svar, 0, &[val(&svar, "Stor.jpg", Till::Malet)]).unwrap();
    let [post] = &stor.poster[..] else {
        panic!("{:?}", stor.poster)
    };
    assert_eq!(post.sokvag, "Stor.jpg");
    assert!(post.ersatter.is_some());
    nekas("kolon\u{FF1A}.jpg", Till::Malet, "tecken");
    assert!(plan(&svar, 0, &[]).is_err());
    assert!(plan(&svar, 1, &[val(&svar, "bild.jpg", Till::Malet)]).is_err());
    let utanfor = Val {
        rad: 999,
        till: Till::Malet,
    };
    assert!(plan(&svar, 0, &[utanfor]).is_err());
    // Appens egen mapp får aldrig ligga i en jämförd mapp.
    let fore = (a.avbild(), b.avbild());
    let i_kallan = Lager::ny(a.rot().to_owned());
    let fel = i_kallan
        .tillat_kopiering(&svar.profil.par[0], true)
        .unwrap_err();
    assert!(fel.sv.contains("kan inte väljas"), "{}", fel.sv);
    assert!(fore == (a.avbild(), b.avbild()));
}

#[test]
fn filer_som_ser_likadana_ut_kopieras_aldrig_men_kan_flyttas() {
    let (a, b, ut) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv(r"m\lika.jpg", BILD_1, AR_2010)
        .skriv(r"m\Namn.txt", b"n", AR_2010)
        .skriv("ny.jpg", BILD_2, AR_2010);
    b.skriv(r"m\lika.jpg", BILD_1, AR_2010)
        .skriv(r"m\namn.TXT", b"n", AR_2010);
    let svar = jamfor(a.rot(), b.rot());
    let Utfall::Klar(s) = &svar.par[0].utfall else {
        panic!("{:?}", svar.par[0].utfall);
    };
    // De räknas inte som skillnader, men går att visa.
    assert_eq!((s.rader.len(), s.ser_likadana_ut), (1, 2));
    let lika = svar.lika(0);
    let namn: Vec<_> = lika.iter().map(|fil| &*fil.sokvag).collect();
    assert_eq!(namn, [nativ(r"m\lika.jpg"), nativ(r"m\Namn.txt")]);
    assert_eq!((lika[0].bild, &lika[0].nekas), ([true, true], &None));
    assert_eq!(lika[1].sokvag_b.as_deref(), Some(&*nativ(r"m\namn.TXT")));
    // Namn som bara skiljer i stora och små bokstäver är samma fil.
    assert!(lika[1].nekas.is_none());
    assert!(svar.lika(1).is_empty());
    assert_eq!(s.rad(0).unwrap(), s.rader[0]);
    assert_eq!(s.rad(1).unwrap().kategori, Kategori::Lika);
    assert!(s.rad(3).is_none());
    let bild = Plats {
        par: 0,
        rad: 1,
        b: true,
    };
    assert_eq!(svar.bild(bild, 100, None).unwrap(), BILD_1);

    for till in [Till::Kallan, Till::Malet] {
        let vald = [Val { rad: 1, till }];
        let fel = plan(&svar, 0, &vald).unwrap_err();
        assert!(fel.sv.contains("inget att kopiera"), "{}", fel.sv);
    }
    let lager = Lager::ny(ut.rot().join("se.bildsynk.app"));
    let mappar = &svar.profil.par[0];
    lager.tillat_papperskorg(mappar, true).unwrap();
    let bada = [Till::Kallan, Till::Malet].map(|till| Val { rad: 1, till });
    let (flytt, _) = tillaten_flytt(&svar, &lager, 0, &bada).unwrap();
    let poster: Vec<_> = (flytt.poster.iter())
        .map(|post| (&*post.sokvag, post.till, post.ersatter))
        .collect();
    assert_eq!(
        poster,
        [
            (&*nativ(r"m\lika.jpg"), Till::Kallan, None),
            (&*nativ(r"m\lika.jpg"), Till::Malet, None)
        ]
    );
}

#[test]
fn en_tom_mapp_kan_kopieras_men_inte_laggas_i_papperskorgen() {
    let (a, b, ut) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.mapp(r"Familj\Höst");
    a.skriv("bild.jpg", BILD_1, AR_2010);
    b.skriv(r"Bilder\bild.jpg", BILD_1, AR_2010);
    let svar = jamfor(a.rot(), b.rot());
    let host = val(&svar, &nativ(r"Familj\Höst"), Till::Malet);
    let bild = val(&svar, "bild.jpg", Till::Malet);
    let plan = plan(&svar, 0, &[host, bild]).unwrap();
    let poster: Vec<_> = (plan.poster.iter())
        .map(|post| (&*post.sokvag, post.mapp))
        .collect();
    assert_eq!(
        poster,
        [(&*nativ(r"Familj\Höst"), true), ("bild.jpg", false)]
    );
    let lager = Lager::ny(ut.rot().join("se.bildsynk.app"));
    lager.tillat_papperskorg(&svar.profil.par[0], true).unwrap();
    let host = val(&svar, &nativ(r"Familj\Höst"), Till::Kallan);
    let fel = tillaten_flytt(&svar, &lager, 0, &[host]).unwrap_err();
    assert!(fel.sv.contains("tom mapp"), "{}", fel.sv);
}

#[test]
fn en_mapp_i_den_andra_ger_ingen_plan() {
    let a = Testmapp::ny();
    a.skriv(r"inre\b.jpg", b"b", AR_2010)
        .skriv("a.jpg", b"a", AR_2010);
    let svar = jamfor(a.rot(), &a.rot().join("inre"));
    let fel = plan(&svar, 0, &[val(&svar, "a.jpg", Till::Malet)]).unwrap_err();
    assert!(fel.sv.contains("ligger i den andra"), "{}", fel.sv);
}

#[test]
fn papperskorgen_tillats_for_sig() {
    let (a, b, ut) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv("olika.jpg", BILD_1, AR_2010)
        .skriv("ny.jpg", BILD_1, AR_2010);
    b.skriv("olika.jpg", BILD_2, AR_2025);
    let svar = jamfor(a.rot(), b.rot());
    let lager = Lager::ny(ut.rot().join("se.bildsynk.app"));
    let mappar = &svar.profil.par[0];
    let valda = [val(&svar, "olika.jpg", Till::Malet)];
    lager.tillat_kopiering(mappar, true).unwrap();
    lager.tillat_natverk(mappar, Sida::Mal, true).unwrap();
    assert!(tillaten_flytt(&svar, &lager, 0, &valda).is_err());
    lager.tillat_papperskorg(mappar, true).unwrap();
    // Nätverket är tillåtet så länge något av de två är på.
    lager.tillat_kopiering(mappar, false).unwrap();
    assert_eq!(lager.tillatet(mappar).natverk, [false, true]);
    let sokvagar = [&mappar.a, &mappar.b].map(|mapp| mapp.sokvag.clone());
    assert!(lager.tillatna_mappar(&sokvagar).is_none());

    // Filen är den som ligger på sidan, inte den som skulle kopieras dit.
    let (plan, _) = tillaten_flytt(&svar, &lager, 0, &valda).unwrap();
    assert_eq!(
        (plan.poster[0].till, plan.poster[0].ersatter),
        (Till::Malet, None)
    );
    assert_eq!(
        plan.poster[0].fil.andrad,
        (AR_2025 + 11_644_473_600) * 10_000_000
    );
    let saknas = [val(&svar, "ny.jpg", Till::Malet)];
    assert!(tillaten_flytt(&svar, &lager, 0, &saknas).is_err());

    for plats in [r"C:\En", "", r"C:\En"] {
        lager.valj_korgplats(mappar, Sida::Mal, plats).unwrap();
    }
    assert_eq!(lager.korgplatser(mappar, Sida::Mal), ["", r"C:\En"]);
    assert!(lager.korgplatser(mappar, Sida::Kalla).is_empty());
    lager.tillat_papperskorg(mappar, false).unwrap();
    lager.tillat_kopiering(mappar, true).unwrap();
    assert_eq!(lager.tillatet(mappar).natverk, [false; 2]);
    assert!(lager.tillatna_mappar(&sokvagar).is_some());
}
