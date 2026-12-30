//! Schemat: när det är dags, vad som sparas och vilka filer som får kopieras.

use std::collections::BTreeMap;

use karna::plan::Till;
use testdata::{nativ, Testmapp, AR_2010, AR_2025, BILD_1};
use tjanst::korning::{kor, Sammanfattning, Styrning, Svar, Utfall};
use tjanst::korningar::{self, Korningspost};
use tjanst::lager::Lager;
use tjanst::minne::Kanda;
use tjanst::planering::{plan, Val};
use tjanst::profil::{Mapp, Mappar, Profil};
use tjanst::schema::*;

fn schema(aven_stangt: bool) -> Schema {
    Schema {
        id: String::new(),
        namn: String::new(),
        pa: true,
        dagar: [true; 7],
        timme: 12,
        minut: 0,
        aven_stangt,
        kopiera: true,
        riktning: Riktning::BadaHall,
        notis: true,
    }
}

fn profil(namn: &str, a: &Testmapp, b: &Testmapp) -> Profil {
    let mapp = |mapp: &Testmapp| Mapp {
        sokvag: mapp.rot().display().to_string(),
        volym: None,
    };
    Profil {
        namn: namn.to_owned(),
        par: vec![Mappar {
            a: mapp(a),
            b: mapp(b),
            urval: BTreeMap::new(),
        }],
        ..Profil::ny()
    }
}

#[test]
fn en_missad_tid_kors_en_gang() {
    let (a, b, app) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    let lager = Lager::ny(app.rot().join("se.bildsynk.app"));
    let mut p = profil("Bilder", &a, &b);
    lager.spara(p.clone(), None).unwrap();
    let nu = minuter().unwrap();
    let dags = |lager: &Lager, nar| att_kora(lager, true, i64::MIN, nar);
    let dygn = 24 * 60;
    assert!(dags(&lager, nu + 3 * dygn).is_empty(), "inget schema");

    assert!(spara(&lager, "Finns inte", schema(true)).is_err());
    let id = spara(&lager, "Bilder", schema(true)).unwrap();
    // Dagens tid kan redan ha varit. Då är det nästa som gäller.
    assert!(dags(&lager, nu).is_empty());
    assert_eq!(dags(&lager, nu + 3 * dygn), [id.as_str()]);
    assert!(att_kora(&lager, false, i64::MIN, nu + 3 * dygn).is_empty());
    // En tid innan fönstret öppnades räknas inte.
    assert!(att_kora(&lager, true, nu + 4 * dygn, nu + 3 * dygn).is_empty());

    // Schemat följer med när profilen sparas om, och när den byter namn.
    p.namn = "Foton".to_owned();
    let sparade = lager.spara(p, Some("Bilder")).unwrap();
    assert_eq!(sparade[0].scheman.len(), 1);
    assert_eq!(sparade[0].scheman[0].id, id);
    assert!(dags(&lager, nu).is_empty());
    assert_eq!(dags(&lager, nu + 2 * dygn), [id.as_str()]);

    assert!(!kors(&lager));
    let pagaende = Pagaende::borja(&lager, &id).unwrap().unwrap();
    assert!(kors(&lager) && ska_stoppa(&lager).is_none());
    assert!(Pagaende::borja(&lager, &id).unwrap().is_none());
    assert_eq!(senaste(&lager, &id).unwrap().0.klar, None);
    for stopp in [Stopp::Pausa, Stopp::Stoppa] {
        stoppa(&lager, stopp).unwrap();
        assert_eq!(ska_stoppa(&lager), Some(stopp));
    }
    let par = Parkorning {
        kopierade: 3,
        ..Parkorning::default()
    };
    let korning = pagaende.klar(vec![par], None).unwrap();
    assert!(!kors(&lager) && korning.klar.is_some() && !korning.titta());
    assert_eq!(senaste(&lager, &id), Some((korning.clone(), false)));
    sedd(&lager, &id).unwrap();
    assert_eq!(senaste(&lager, &id), Some((korning, true)));

    satt_pa(&lager, &id, false).unwrap();
    assert!(dags(&lager, nu + 3 * dygn).is_empty());
    satt_pa(&lager, &id, true).unwrap();
    assert_eq!(dags(&lager, nu + 3 * dygn), [id.as_str()]);

    minns_synkat(&lager, &id, "ett par", true).unwrap();
    assert!(synkat(&lager, &id, "ett par") && !synkat(&lager, &id, "ett annat"));
    minns_synkat(&lager, &id, "ett par", false).unwrap();
    assert!(!synkat(&lager, &id, "ett par"));

    minns_malet(&lager, &id, "F:", 7).unwrap();
    // Ett mål som har blivit tomt får inte glömma att det hade filer.
    minns_malet(&lager, &id, "F:", 0).unwrap();
    assert_eq!(
        (i_malet(&lager, &id, "F:"), i_malet(&lager, &id, "G:")),
        (7, 0)
    );

    radera(&lager, &id).unwrap();
    assert!(dags(&lager, nu + 3 * dygn).is_empty());
    assert_eq!(senaste(&lager, &id), None);
    assert!(satt_pa(&lager, &id, true).is_err());
}

#[test]
fn en_pausad_korning_vantar_och_raknas_ihop() {
    let (a, b, app) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    let lager = Lager::ny(app.rot().join("se.bildsynk.app"));
    lager.spara(profil("Bilder", &a, &b), None).unwrap();
    let id = spara(&lager, "Bilder", schema(true)).unwrap();
    let nu = minuter().unwrap();
    let mappar = ["K", "M"].map(str::to_owned);
    let par = |kopierade, overifierade, rapport: &str| Parkorning {
        mappar: mappar.clone(),
        kopierade,
        overifierade,
        rapporter: vec![rapport.to_owned()],
        jamford: true,
        ..Parkorning::default()
    };
    let paus = Paus {
        steg: Steg::Verifierar,
        anda: Anda::Kopiera,
        ..Paus::default()
    };
    let borja = || Pagaende::borja(&lager, &id).unwrap().unwrap();
    let forst = borja();
    assert_eq!(forst.fortsatter(), None);
    let forst = forst
        .klar(vec![par(5, 2, "1")], Some(paus.clone()))
        .unwrap();
    assert!(forst.klar.is_none() && !forst.id.is_empty());
    assert!(att_kora(&lager, true, i64::MIN, nu + 3 * 24 * 60).is_empty());
    let filer = |mapp: &str| Parfiler {
        mappar: mappar.clone(),
        borttagna: vec![(Till::Malet, mapp.to_owned())],
        ..Parfiler::default()
    };
    let post = |korning: &Korning| Korningspost {
        id: korning.id.clone(),
        korning: korning.clone(),
        ..Korningspost::default()
    };
    korningar::spara(&lager, post(&forst), vec![filer("a")]).unwrap();

    // Pausas jämförelsen försvinner inget av det som hände före den.
    let igen = borja();
    assert_eq!(igen.fortsatter(), Some(Anda::Kopiera));
    let avbruten = Parkorning {
        mappar: mappar.clone(),
        ..Parkorning::default()
    };
    let igen = igen.klar(vec![avbruten], Some(paus.clone())).unwrap();
    assert_eq!((&igen.id, igen.par[0].kopierade), (&forst.id, 5));
    assert_eq!(igen.par[0].overifierade, 2);

    let sist = Parkorning {
        lika: 10,
        efterat: 3,
        ..par(4, 0, "2")
    };
    let klar = borja().klar(vec![sist], None).unwrap();
    let nu_par = &klar.par[0];
    assert_eq!((nu_par.kopierade, nu_par.efterat), (11, 1));
    assert_eq!((nu_par.lika, nu_par.overifierade), (3, 0));
    assert_eq!(nu_par.rapporter, ["1", "2"]);
    assert_eq!((&klar.id, &klar.borjade), (&forst.id, &forst.borjade));
    assert!(klar.klar.is_some() && klar.pausad.is_none());
    korningar::spara(&lager, post(&klar), vec![filer("b")]).unwrap();
    assert_eq!(korningar::lista(&lager).len(), 1);
    let (last, filer) = korningar::las(&lager, &klar.id).unwrap();
    assert_eq!((last.korning, filer[0].borttagna.len()), (klar, 2));
    assert!(korningar::las(&lager, "finns inte").is_err());

    // En pausad körning som stoppas börjar inte om.
    let igen = borja().klar(vec![par(1, 1, "3")], Some(paus)).unwrap();
    korningar::spara(&lager, post(&igen), Vec::new()).unwrap();
    avsluta_pausad(&lager, &id).unwrap();
    let (slut, sett) = senaste(&lager, &id).unwrap();
    assert!(sett && slut.klar.is_some() && slut.pausad.is_none());
    assert_eq!(korningar::lista(&lager)[0].korning, slut);
    assert_eq!(borja().fortsatter(), None);
}

#[test]
fn det_som_ar_atgardat_vantar_inte_langre() {
    let (a, b, app) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    let lager = Lager::ny(app.rot().join("se.bildsynk.app"));
    lager.spara(profil("Bilder", &a, &b), None).unwrap();
    let id = spara(&lager, "Bilder", schema(true)).unwrap();
    let mappar = ["K", "M"].map(str::to_owned);
    let fil = |namn: &str| Listfil {
        kalla: Some(namn.to_owned()),
        mal: Some(namn.to_owned()),
        vad: None,
    };
    let par = Parkorning {
        mappar: mappar.clone(),
        vantar: 2,
        ..Parkorning::default()
    };
    let pagaende = Pagaende::borja(&lager, &id).unwrap().unwrap();
    pagaende.klar(vec![par], None).unwrap();
    let grupp = Grupp {
        slag: Slag::Skiljer,
        antal: 2,
        filer: vec![fil(&nativ(r"2026\a.jpg")), fil("b.jpg")],
    };
    let par = Parfiler {
        mappar: mappar.clone(),
        grupper: vec![grupp],
        ..Parfiler::default()
    };
    spara_filer(&lager, &id, vec![par]).unwrap();
    let annat = ["K", "annat"].map(str::to_owned);
    atgardade(&lager, &annat, ["b.jpg"]).unwrap();
    assert_eq!(senaste(&lager, &id).unwrap().0.par[0].vantar, 2);
    atgardade(&lager, &mappar, [&*nativ(r"2026\A.jpg"), "c.jpg"]).unwrap();
    assert_eq!(senaste(&lager, &id).unwrap().0.par[0].vantar, 1);
    let kvar = filer(&lager, &id);
    assert_eq!(kvar[0].grupper[0].filer, [fil("b.jpg")]);
    atgardade(&lager, &mappar, ["b.jpg"]).unwrap();
    assert!(filer(&lager, &id)[0].grupper.is_empty());
}

#[test]
fn flera_scheman_for_samma_profil() {
    let (a, b, app) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    let lager = Lager::ny(app.rot().join("se.bildsynk.app"));
    for namn in ["Bilder", "Foton"] {
        lager.spara(profil(namn, &a, &b), None).unwrap();
    }
    let i = |timme, namn: &str| Schema {
        timme,
        namn: namn.to_owned(),
        ..schema(true)
    };
    let kvall = spara(&lager, "Bilder", i(20, " Varje kväll ")).unwrap();
    let morgon = spara(&lager, "Bilder", i(8, "")).unwrap();
    let foton = spara(&lager, "Foton", i(12, "")).unwrap();
    assert!(kvall != morgon && morgon != foton);
    // Den 1 januari 2100. Den tidigaste missade tiden körs först.
    let midnatt = 47_482 * 24 * 60;
    let dags = |nar| att_kora(&lager, true, i64::MIN, nar);
    assert_eq!(dags(midnatt), [morgon.as_str(), &foton, &kvall]);

    // Ett schema kan byta profil och behåller sitt id.
    let mut andrat = lager.profiler().unwrap()[0].scheman[0].clone();
    assert_eq!((andrat.namn.as_str(), &andrat.id), ("Varje kväll", &kvall));
    andrat.timme = 6;
    assert_eq!(spara(&lager, "Foton", andrat.clone()).unwrap(), kvall);
    let antal = || -> Vec<usize> {
        let profiler = lager.profiler().unwrap();
        profiler.iter().map(|p| p.scheman.len()).collect()
    };
    assert_eq!(antal(), [1, 2]);
    assert_eq!(dags(midnatt), [kvall.as_str(), &morgon, &foton]);

    lager.ta_bort("Foton").unwrap();
    assert_eq!(dags(midnatt), [morgon.as_str()]);
    assert!(spara(&lager, "Bilder", andrat).is_err());
}

#[test]
fn schemat_fran_0_12_0_foljer_med() {
    let (a, b, app) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    let egen = app.rot().join("se.bildsynk.app");
    let lager = Lager::ny(egen.clone());
    let mut p = profil("Synka", &a, &b);
    lager.spara(p.clone(), None).unwrap();
    // Så såg filerna ut i 0.12.0.
    let fil = egen.join("profiler.json");
    let nytt = std::fs::read_to_string(&fil).unwrap();
    let gammalt = r#""schema": {"dagar": [true, true, true, true, true, true, true],
        "timme": 20, "minut": 15, "aven_stangt": true, "kopiera": true, "riktning": "till_malet"}"#;
    let gammal = nytt.replace("\"scheman\": []", gammalt);
    assert_ne!(gammal, nytt);
    app.skriv(r"se.bildsynk.app\profiler.json", gammal.as_bytes(), AR_2025);
    let lage = r#"{"Synka": {"till": 5, "korning": {"borjade": "2026-12-28 20:15",
        "klar": "2026-12-28 20:15", "par": []}, "sedd": true}}"#;
    app.skriv(r"se.bildsynk.app\schemalage.json", lage.as_bytes(), AR_2025);

    p.namn = "Nytt namn".to_owned();
    let sparade = lager.spara(p, Some("Synka")).unwrap();
    let schema = &sparade[0].scheman[0];
    assert!(schema.pa && schema.notis && schema.namn.is_empty());
    assert_eq!((schema.timme, schema.minut), (20, 15));
    let (korning, sedd) = senaste(&lager, &schema.id).unwrap();
    assert!(sedd && korning.borjade == "2026-12-28 20:15");
    let dags = att_kora(&lager, true, i64::MIN, 47_482 * 24 * 60);
    assert_eq!(dags, [schema.id.as_str()]);
}

/// Två mappar som jämförs, med ett minne mellan jämförelserna.
struct Synk {
    a: Testmapp,
    b: Testmapp,
    _app: Testmapp,
    lager: Lager,
    profil: Profil,
}

impl Synk {
    fn ny() -> Self {
        let (a, b, app) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
        Self {
            profil: profil("Prov", &a, &b),
            lager: Lager::ny(app.rot().join("se.bildsynk.app")),
            _app: app,
            a,
            b,
        }
    }

    fn bada(&self, filer: &[&str]) {
        for sida in [&self.a, &self.b] {
            for fil in filer {
                sida.skriv(fil, fil.as_bytes(), AR_2010);
            }
        }
    }

    fn jamfor(&self) -> Svar {
        Svar {
            par: kor(&self.profil, &[], &self.lager, None, &Styrning::default()),
            profil: self.profil.clone(),
        }
    }

    fn kanda(&self) -> Kanda {
        Kanda::las(&self.lager, &self.profil.par[0]).unwrap()
    }
}

fn summa(svar: &Svar) -> &Sammanfattning {
    let Utfall::Klar(s) = &svar.par[0].utfall else {
        panic!("{:?}", svar.par[0].utfall);
    };
    s
}

/// Vart filerna ska, i bokstavsordning.
fn dit<'a>(s: &'a Sammanfattning, val: &[Val]) -> Vec<(&'a str, Till)> {
    let mut ut: Vec<_> = val.iter().map(|val| (namn(s, val.rad), val.till)).collect();
    ut.sort_by_key(|(namn, _)| *namn);
    ut
}

fn namn(s: &Sammanfattning, rad: usize) -> &str {
    let rad = &s.rader[rad];
    &rad.a.as_ref().or(rad.b.as_ref()).unwrap().sokvag
}

/// Filerna som väntar: om de räknas som raderade, och varför.
fn vantar<'a>(s: &'a Sammanfattning, arbete: &'a Arbete) -> BTreeMap<&'a str, (bool, &'a str)> {
    let vantar = arbete.vantar.iter();
    vantar
        .map(|(rad, v)| (namn(s, *rad), (v.raderad, &*v.text.sv)))
        .collect()
}

#[test]
fn fran_kalla_till_mal_fylls_bara_pa() {
    let p = Synk::ny();
    p.bada(&["lika.jpg", "raderad.jpg"]);
    p.jamfor();
    p.b.ta_bort("raderad.jpg");
    p.a.skriv("ny.jpg", b"ny", AR_2010)
        .skriv("skiljer.jpg", b"ett", AR_2010)
        .skriv(r"2010\bild.jpg", b"samma innehall", AR_2010)
        .mapp("Tom");
    p.b.skriv("bara i b.jpg", b"i b", AR_2010)
        .skriv("skiljer.jpg", b"annat", AR_2025)
        .skriv(r"2011\bild.jpg", b"samma innehall", AR_2010)
        .mapp("Bara i b");
    let svar = p.jamfor();
    let s = summa(&svar);
    let arbete = fyll_pa(s);
    assert_eq!(
        dit(s, &arbete.kopiera),
        [&*nativ(r"2010\bild.jpg"), "Tom", "ny.jpg", "raderad.jpg"].map(|fil| (fil, Till::Malet))
    );
    assert!(arbete.rensa.is_empty() && arbete.tomma.is_empty());
    let plan = plan(&svar, 0, &arbete.kopiera).unwrap();
    assert!(plan.poster.iter().all(|post| post.ersatter.is_none()));
    assert_eq!(skiljer(s), 1);
}

#[test]
fn at_bada_hall_foljer_nytt_andrat_och_raderat_med() {
    let p = Synk::ny();
    p.bada(&[
        "andrad a.txt",
        "andrad b.txt",
        "andrad bada.txt",
        "raderad a.jpg",
        "raderad b.jpg",
        "raderad och andrad.txt",
        "lika.jpg",
    ]);
    for sida in [&p.a, &p.b] {
        sida.mapp("Raderad mapp");
    }
    p.a.skriv("skilde redan.jpg", b"ett", AR_2010);
    p.b.skriv("skilde redan.jpg", b"annat", AR_2025);
    p.jamfor();

    p.a.skriv("andrad a.txt", b"ny i a", AR_2025)
        .skriv("andrad bada.txt", b"a", AR_2025)
        .skriv("raderad och andrad.txt", b"andrad", AR_2025)
        .skriv("ny a.jpg", b"ny", AR_2025)
        .mapp("Ny mapp");
    p.b.skriv("andrad b.txt", b"ny i b", AR_2025)
        .skriv("andrad bada.txt", b"bb", AR_2025)
        .skriv("ny b.jpg", b"ny", AR_2025);
    p.a.ta_bort("raderad a.jpg");
    p.b.ta_bort("raderad b.jpg");
    p.b.ta_bort("raderad och andrad.txt");
    p.b.ta_bort_mapp("Raderad mapp");
    let svar = p.jamfor();
    let s = summa(&svar);

    let nya = [
        ("Ny mapp", Till::Malet),
        ("ny a.jpg", Till::Malet),
        ("ny b.jpg", Till::Kallan),
    ];
    let arbete = synka(s, &p.kanda(), true, Anda::Nej);
    assert_eq!(
        dit(s, &arbete.kopiera),
        [
            nya[0],
            ("andrad a.txt", Till::Malet),
            ("andrad b.txt", Till::Kallan),
            nya[1],
            nya[2],
        ]
    );
    // Sidan där filen fortfarande ligger.
    let rensa = [
        ("raderad a.jpg", Till::Malet),
        ("raderad b.jpg", Till::Kallan),
    ];
    assert_eq!(dit(s, &arbete.rensa), rensa);
    assert_eq!(dit(s, &arbete.tomma), [("Raderad mapp", Till::Kallan)]);
    let vantande = vantar(s, &arbete);
    assert_eq!(vantande.len(), 3);
    assert_eq!(
        vantande["andrad bada.txt"],
        (false, "Ändrad på båda sidor.")
    );
    let (raderad, varfor) = vantande["raderad och andrad.txt"];
    assert!(raderad && varfor == "Raderad i Mål, men ändrad i Källa.");
    assert!(vantande["skilde redan.jpg"].1.starts_with("Skilde redan"));
    assert_eq!((arbete.borta.i_kallan, arbete.borta.i_malet), (1, 2));

    // Utan papperskorgen ersätts och rensas inget.
    let utan = synka(s, &p.kanda(), false, Anda::Nej);
    assert_eq!(dit(s, &utan.kopiera), nya);
    assert!(utan.rensa.is_empty());
    let vantande = vantar(s, &utan);
    for fil in ["andrad a.txt", "andrad b.txt", "raderad a.jpg"] {
        assert!(vantande[fil].1.contains("Tillåt papperskorgen"), "{fil}");
    }

    // Kopiera tillbaka allt som är raderat.
    let igen = synka(s, &p.kanda(), true, Anda::Kopiera);
    assert!(igen.rensa.is_empty() && igen.tomma.is_empty());
    let kopieras = dit(s, &igen.kopiera);
    for fil in [
        ("Raderad mapp", Till::Malet),
        ("raderad a.jpg", Till::Kallan),
        ("raderad b.jpg", Till::Malet),
        ("raderad och andrad.txt", Till::Malet),
    ] {
        assert!(kopieras.contains(&fil), "{fil:?}");
    }
}

#[test]
fn forsta_gangen_kopieras_bara_det_som_saknas() {
    let p = Synk::ny();
    p.bada(&["andrad.jpg", "raderad.jpg", "lika.jpg"]);
    p.jamfor();
    p.a.skriv("andrad.jpg", b"ny", AR_2025);
    p.b.ta_bort("raderad.jpg");
    let svar = p.jamfor();
    let s = summa(&svar);
    let mut kanda = p.kanda();
    kanda.borja_om(s);
    let arbete = synka(s, &kanda, true, Anda::Nej);
    assert_eq!(dit(s, &arbete.kopiera), [("raderad.jpg", Till::Malet)]);
    assert!(arbete.rensa.is_empty());
    assert_eq!(vantar(s, &arbete).len(), 1);
    // Filen som var lika följer med om den raderas nästa gång.
    kanda.spara(&p.lager).unwrap();
    p.a.ta_bort("lika.jpg");
    let svar = p.jamfor();
    let s = summa(&svar);
    let arbete = synka(s, &p.kanda(), true, Anda::Nej);
    assert_eq!(dit(s, &arbete.rensa), [("lika.jpg", Till::Malet)]);
}

#[test]
fn en_trasig_eller_angrad_fil_vantar() {
    let p = Synk::ny();
    p.bada(&["en timme.jpg", "angrad.jpg", "raderad.jpg"]);
    for sida in [&p.a, &p.b] {
        sida.skriv("trasig.jpg", BILD_1, AR_2010);
    }
    p.jamfor();
    p.a.skriv("en timme.jpg", b"en timme.jpg", AR_2010 + 3600)
        .skriv("trasig.jpg", &BILD_1[..BILD_1.len() / 2], AR_2025)
        .skriv("angrad.jpg", b"ny", AR_2025);
    p.b.ta_bort("raderad.jpg");
    let svar = p.jamfor();
    let s = summa(&svar);
    let mut kanda = p.kanda();
    kanda
        .osaker(&p.lager, ["angrad.jpg", "raderad.jpg"])
        .unwrap();
    let arbete = synka(s, &kanda, true, Anda::Nej);
    assert!(
        arbete.kopiera.is_empty() && arbete.rensa.is_empty(),
        "{arbete:?}"
    );
    // Samma innehåll med en timmes skillnad räknas som lika.
    assert_eq!((vantar(s, &arbete).len(), arbete.lika.len()), (3, 1));
    assert!(vantar(s, &arbete)
        .values()
        .all(|(_, text)| !text.is_empty()));
    // I papperskorgen och tillbaka: filen är ny.
    kanda.glom(&p.lager, ["raderad.jpg"]).unwrap();
    let arbete = synka(s, &kanda, true, Anda::Nej);
    assert_eq!(dit(s, &arbete.kopiera), [("raderad.jpg", Till::Malet)]);
}

#[test]
fn en_aldre_fil_ersatter_aldrig_en_nyare() {
    let p = Synk::ny();
    for sida in [&p.a, &p.b] {
        sida.skriv("redigerad.txt", b"redigerad", AR_2025);
    }
    p.jamfor();
    // Originalet läggs tillbaka i Källa. Källa är ändrad, men äldre.
    p.a.skriv("redigerad.txt", b"original", AR_2010);
    let svar = p.jamfor();
    let s = summa(&svar);
    let arbete = synka(s, &p.kanda(), true, Anda::Nej);
    assert!(arbete.kopiera.is_empty());
    assert!(vantar(s, &arbete)["redigerad.txt"]
        .1
        .starts_with("Ändrad i Källa, men filen i Mål har ett nyare ändringsdatum"));
}

#[test]
fn namn_med_andra_bokstaver_ersatts_som_vanligt() {
    let p = Synk::ny();
    p.bada(&["text.TXT"]);
    p.jamfor();
    // Redigeringsprogrammet sparade med små bokstäver.
    p.a.ta_bort("text.TXT");
    p.a.skriv("text.txt", b"svartvit", AR_2025);
    let svar = p.jamfor();
    let s = summa(&svar);
    let arbete = synka(s, &p.kanda(), true, Anda::Nej);
    assert_eq!(dit(s, &arbete.kopiera), [("text.txt", Till::Malet)]);
    let plan = plan(&svar, 0, &arbete.kopiera).unwrap();
    assert_eq!(plan.poster[0].sokvag, "text.txt");
    assert!(plan.poster[0].ersatter.is_some());
}
