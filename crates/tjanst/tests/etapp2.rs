//! Etapp 2: välja mappar, mappträd, profiler och körning av flera par.

use std::collections::BTreeMap;
use std::path::Path;

use karna::filter::Filter;
#[cfg(windows)]
use karna::text::Text;
use karna::volym::{Enhet, Enhetstyp};
use testdata::{nativ, Minneskalla, Testmapp, AR_2010, AR_2025, BILD_1, BILD_2};
use tjanst::korning::{kor, Sammanfattning, Styrning, Utfall};
use tjanst::lager::Lager;
use tjanst::mappval::{hitta, start, valj, visa};
use tjanst::profil::{Mapp, Mappar, Profil};
use tjanst::trad::grenar;

fn mapp(sokvag: &Path) -> Mapp {
    Mapp {
        sokvag: sokvag.display().to_string(),
        volym: None,
    }
}

fn par(a: &Path, b: &Path) -> Mappar {
    Mappar {
        a: mapp(a),
        b: mapp(b),
        urval: BTreeMap::new(),
    }
}

fn profil(namn: &str, par: Vec<Mappar>) -> Profil {
    Profil {
        namn: namn.to_owned(),
        par,
        ..Profil::ny()
    }
}

fn lager(app: &Testmapp) -> Lager {
    Lager::ny(app.rot().join("se.bildsynk.app"))
}

fn klar(utfall: &Utfall) -> &Sammanfattning {
    match utfall {
        Utfall::Klar(s) => s,
        annat => panic!("{annat:?}"),
    }
}

#[test]
fn profil_med_tva_par_sparas_och_oppnas() {
    let (app, a, b) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    let mut ny = profil(
        " Hela arkivet ",
        vec![
            par(&a.mapp("ett"), &b.mapp("ett")),
            par(&a.mapp("två"), &b.mapp("två")),
        ],
    );
    ny.par[1].urval.insert("2010\\fest".to_owned(), false);
    ny.filter.push("*.tmp".to_owned());
    lager(&app).spara(ny.clone(), None).unwrap();

    ny.namn = "Hela arkivet".to_owned();
    assert_eq!(lager(&app).profiler().unwrap(), [ny]);
}

#[test]
fn profil_andras_byter_namn_och_tas_bort() {
    let (app, a, b) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    let lager = lager(&app);
    let par = vec![par(a.rot(), b.rot())];
    lager.spara(profil("Ett", par.clone()), None).unwrap();
    lager.spara(profil("Två", par.clone()), None).unwrap();
    assert!(lager.spara(profil("ett", par.clone()), None).is_err());
    assert!(lager
        .spara(profil("ETT", par.clone()), Some("Två"))
        .is_err());
    lager.spara(profil("ETT", par), Some("Ett")).unwrap();
    let namn = |p: Vec<Profil>| p.into_iter().map(|p| p.namn).collect::<Vec<_>>();
    assert_eq!(namn(lager.profiler().unwrap()), ["ETT", "Två"]);
    assert_eq!(namn(lager.ta_bort("ETT").unwrap()), ["Två"]);
    assert_eq!(namn(lager.profiler().unwrap()), ["Två"]);
}

#[test]
fn ofullstandig_profil_sparas_inte() {
    let (app, a) = (Testmapp::ny(), Testmapp::ny());
    let lager = lager(&app);
    let halv = Mappar {
        b: mapp(Path::new("")),
        ..par(a.rot(), a.rot())
    };
    assert!(lager.spara(profil("Tom", vec![]), None).is_err());
    assert!(lager.spara(profil("Halv", vec![halv]), None).is_err());
    assert!(lager
        .spara(profil(" ", vec![par(a.rot(), a.rot())]), None)
        .is_err());
    assert_eq!(lager.profiler().unwrap(), []);
}

#[test]
fn trasig_profilfil_skrivs_inte_over() {
    let (app, a, b) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    for text in ["{trasig", r#"{"format": 99, "profiler": []}"#] {
        app.skriv("se.bildsynk.app/profiler.json", text.as_bytes(), AR_2025);
        let fore = app.avbild();
        let lager = lager(&app);
        assert!(lager.profiler().is_err());
        let ny = profil("Ny", vec![par(a.rot(), b.rot())]);
        assert!(lager.spara(ny, None).is_err());
        assert!(lager.ta_bort("Ny").is_err());
        assert!(fore == app.avbild());
    }
}

/// Säkerhetskrav 3: appen skriver aldrig i en mapp som jämförs.
#[test]
fn appens_egen_mapp_kan_inte_jamforas() {
    let (app, b) = (Testmapp::ny(), Testmapp::ny());
    let lager = lager(&app);
    let egen = app.mapp("se.bildsynk.app");
    let i_egen = app.mapp("se.bildsynk.app/EBWebView");
    let fore = app.avbild();
    for vald in [app.rot(), &egen, &i_egen] {
        assert!(valj(&vald.display().to_string(), &[], &lager).is_err());
        let ny = profil("Fel", vec![par(b.rot(), vald)]);
        assert!(lager.spara(ny.clone(), None).is_err());
        let svar = kor(&ny, &[], &lager, None, &Styrning::default());
        assert!(matches!(svar[0].utfall, Utfall::GickInte(_)));
    }
    assert!(fore == app.avbild());
    assert!(valj(&b.rot().display().to_string(), &[], &lager).is_ok());
}

#[test]
fn mapplistan_visar_bara_mappar() {
    let a = Testmapp::ny();
    a.skriv("bild.jpg", BILD_1, AR_2010);
    for namn in ["Öland", "2010", "@eaDir", "[Originals]"] {
        a.mapp(namn);
    }
    let visning = visa(&format!(" \"{}\" ", a.rot().display())).unwrap();
    let namn: Vec<_> = visning.mappar.iter().map(|m| m.namn.as_str()).collect();
    assert_eq!(namn, ["2010", "[Originals]", "Öland"]);
    let upp = visning.upp.unwrap();
    assert_eq!(Path::new(&upp), a.rot().parent().unwrap());
    assert_eq!(visa(&visning.mappar[0].sokvag).unwrap().mappar, []);
}

#[test]
fn felaktiga_sokvagar_forklaras() {
    let app = Testmapp::ny();
    for text in ["", "Bilder", "\\Bilder", "C:Bilder", "Volumes/Foton"] {
        assert!(
            visa(text).unwrap_err().sv.contains("hela sökvägen"),
            "{text}"
        );
    }
    let saknas = app.rot().join("saknas").display().to_string();
    assert!(visa(&saknas).unwrap_err().sv.contains("Hittades inte"));
    #[cfg(windows)]
    assert!(visa("c:").is_ok_and(|v| v.sokvag == "c:\\" && v.upp.is_none()));
}

#[cfg(windows)]
fn enhet(bokstav: char, volym: Option<u32>) -> Enhet {
    Enhet {
        bokstav,
        namn: String::new(),
        typ: Enhetstyp::Flyttbar,
        volym,
    }
}

#[cfg(windows)]
#[test]
fn disken_kanns_igen_pa_serienumret() {
    let vald = Mapp {
        sokvag: "E:\\Bilder".to_owned(),
        volym: Some(7),
    };
    let hitta = |enheter: &[Enhet]| hitta(&vald, enheter);
    let samma = hitta(&[enhet('E', Some(7)), enhet('F', Some(7))]).unwrap();
    assert_eq!(samma, ("E:\\Bilder".into(), None));

    let (flyttad, meddelande) = hitta(&[enhet('E', Some(1)), enhet('F', Some(7))]).unwrap();
    assert_eq!(flyttad, Path::new("F:\\Bilder"));
    assert!(meddelande.unwrap().sv.contains("från E: till F:"));

    let fel = |enheter: &[Enhet]| hitta(enheter).unwrap_err();
    assert!(fel(&[]).sv.contains("inte ansluten"));
    assert!(fel(&[enhet('E', Some(1))]).sv.contains("annan disk"));
    assert!(fel(&[enhet('F', Some(7)), enhet('G', Some(7))])
        .sv
        .contains("Flera"));
}

#[cfg(windows)]
#[test]
fn mappvaljaren_borjar_pa_systemdisken() {
    let mut namngiven = enhet('D', Some(1));
    namngiven.namn = "Arkiv".to_owned();
    let enheter = [namngiven, enhet('E', None)];
    let svar = start(
        Some("C:".to_owned()),
        &[
            (Text::ny("Skrivbordet", "Desktop"), "D:\\Skrivbord".into()),
            (Text::ny("Bilder", "Pictures"), "D:\\Foton".into()),
        ],
        &enheter,
    );
    assert_eq!(svar.sokvag, "C:\\");
    let genvagar: Vec<_> = svar
        .genvagar
        .iter()
        .map(|g| (&*g.namn.sv, &*g.namn.en, &*g.sokvag))
        .collect();
    assert_eq!(
        genvagar,
        [
            ("Skrivbordet", "Desktop", "D:\\Skrivbord"),
            ("Bilder", "Pictures", "D:\\Foton"),
            ("Arkiv (D:)", "Arkiv (D:)", "D:\\"),
            ("Flyttbar disk (E:)", "Removable disk (E:)", "E:\\"),
        ]
    );
    // Utan uppgift om systemdisken används den första.
    assert_eq!(start(None, &[], &enheter).sokvag, "D:\\");
}

#[cfg(not(windows))]
fn enhet(rot: &str, volym: u32) -> Enhet {
    Enhet {
        rot: rot.into(),
        namn: String::new(),
        typ: Enhetstyp::Flyttbar,
        volym: Some(volym),
    }
}

#[cfg(not(windows))]
#[test]
fn disken_kanns_igen_pa_numret() {
    let vald = |sokvag: &str| Mapp {
        sokvag: sokvag.to_owned(),
        volym: Some(7),
    };
    let foton = vald("/Volumes/Foton/Bilder");
    let start = enhet("/", 1);
    let samma = hitta(&foton, &[start.clone(), enhet("/Volumes/Foton", 7)]).unwrap();
    assert_eq!(samma, ("/Volumes/Foton/Bilder".into(), None));

    let ny = enhet("/Volumes/Foton 1", 7);
    for vald in [foton.clone(), vald("/Volumes/Foton/Bilder")] {
        let (flyttad, text) = hitta(&vald, &[start.clone(), ny.clone()]).unwrap();
        assert_eq!(flyttad, Path::new("/Volumes/Foton 1/Bilder"));
        assert!(text.unwrap().sv.contains("från /Volumes/Foton till"));
    }
    let fel = |enheter: &[Enhet]| hitta(&foton, enheter).unwrap_err();
    // Mappen kan finnas kvar på startdisken fast disken är borta.
    assert!(fel(std::slice::from_ref(&start))
        .sv
        .contains("inte ansluten"));
    assert!(fel(&[enhet("/Volumes/Foton", 2)]).sv.contains("annan disk"));
    assert!(fel(&[ny, enhet("/Volumes/B", 7)]).sv.contains("Flera"));

    let hemma = Mapp {
        sokvag: "/Users/prov/Bilder".to_owned(),
        volym: Some(1),
    };
    assert_eq!(hitta(&hemma, &[start]).unwrap().1, None);
}

#[cfg(not(windows))]
#[test]
fn mappvaljaren_borjar_i_hemmappen() {
    let enheter = [enhet("/", 1), enhet("/Volumes/Foton", 2)];
    let svar = start(Some("/Users/prov".to_owned()), &[], &enheter);
    assert_eq!(svar.sokvag, "/Users/prov");
    let genvagar: Vec<_> = svar.genvagar.iter().map(|g| &*g.sokvag).collect();
    assert_eq!(genvagar, ["/", "/Volumes/Foton"]);
    assert_eq!(start(None, &[], &enheter).sokvag, "/");
}

#[test]
fn profil_fran_aldre_version_gar_att_oppna() {
    let app = Testmapp::ny();
    let text = r#"{"format": 1, "profiler": [{"namn": "Prov", "namn_a": "Datorn",
        "namn_b": "NAS", "par": [], "filter": ["*.tmp"]}]}"#;
    app.skriv("se.bildsynk.app/profiler.json", text.as_bytes(), AR_2025);
    let profiler = lager(&app).profiler().unwrap();
    assert_eq!(
        (&*profiler[0].namn, &*profiler[0].filter[0]),
        ("Prov", "*.tmp")
    );
}

#[test]
fn tradet_visar_mappar_fran_bada_sidor() {
    let a = Minneskalla::default()
        .med("Foto/Fest/x", b"")
        .med("foto/Resa/x", b"")
        .med("@eaDir/x", b"")
        .med("bild.jpg", b"");
    let b = Minneskalla::default()
        .med("FOTO/fest/x", b"")
        .med("Bara B/x", b"");
    let filter = Filter::default();
    let rot = [String::new()];
    let overst = grenar(&a, &b, &filter, "", &rot, &rot);
    let [bara_b, foto] = &overst.mappar[..] else {
        panic!("{overst:?}");
    };
    assert_eq!((bara_b.a.len(), bara_b.b.len()), (0, 1));
    assert_eq!(foto.a, ["Foto", "foto"]);
    let under = grenar(&a, &b, &filter, &foto.nyckel, &foto.a, &foto.b);
    let nycklar: Vec<_> = under.mappar.iter().map(|g| g.nyckel.as_str()).collect();
    assert_eq!(nycklar, ["foto\\fest", "foto\\resa"]);
    assert_eq!(under.mappar[0].b, [nativ("FOTO\\fest")]);
}

#[test]
fn tradet_lamnar_aldrig_den_valda_mappen() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    let vald = a.mapp("vald");
    a.mapp("hemlig");
    let kalla = karna::kalla::Diskkalla::ny(&vald).unwrap();
    for ut in ["..", "C:\\", "\\", "x\\..\\.."].map(nativ) {
        if cfg!(not(windows)) && ut.starts_with("C:") {
            continue;
        }
        let svar = grenar(
            &kalla,
            &b.kalla(),
            &Filter::default(),
            "",
            std::slice::from_ref(&ut),
            &[],
        );
        assert_eq!(svar.mappar, [], "{ut}");
        assert!(svar.fel_a.is_some(), "{ut}");
    }
}

#[test]
fn flera_par_jamfors_och_ett_som_saknas_stoppar_inte_resten() {
    let (app, a, b) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv("ett/2010/lika.jpg", BILD_1, AR_2010);
    b.skriv("ett/2010/lika.jpg", BILD_1, AR_2010);
    a.skriv("ett/2010/datum.jpg", BILD_1, AR_2010);
    b.skriv("ett/2010/datum.jpg", BILD_1, AR_2025);
    a.skriv("ett/2010/ny.jpg", BILD_2, AR_2010);
    a.skriv("ett/2010/skräp.tmp", b"x", AR_2010);
    a.skriv("ett/Privat/bort.jpg", BILD_2, AR_2025);
    b.mapp("tom");
    let saknas = b.rot().join("saknas");
    let mut p = profil(
        "Prov",
        vec![
            par(&a.rot().join("ett"), &saknas),
            par(&a.rot().join("ett"), &b.rot().join("ett")),
            par(&a.rot().join("ett"), &b.rot().join("tom")),
        ],
    );
    p.filter.extend(["*.TMP".to_owned(), " ".to_owned()]);
    p.par[1].urval.insert("privat".to_owned(), false);
    let fore = (a.avbild(), b.avbild());
    let styrning = Styrning::default();
    let svar = kor(&p, &[], &lager(&app), None, &styrning);
    assert!(fore == (a.avbild(), b.avbild()), "testmapparna har ändrats");

    let Utfall::GickInte(orsak) = &svar[0].utfall else {
        panic!("{:?}", svar[0]);
    };
    assert!(orsak.sv.starts_with("Mål: ") && orsak.sv.contains("Hittades inte"));

    let s = klar(&svar[1].utfall);
    assert_eq!((s.ser_likadana_ut, s.bara_datum, s.bara_pa_a), (1, 1, 1));
    assert_eq!((s.a.antal, s.a.bortvalda, s.bara_pa_b), (3, 1, 0));
    assert_eq!((&*s.a.dolda[0].monster, s.a.dolda[0].filer), ("*.TMP", 1));
    assert_eq!(svar[1].varningar, []);

    assert_eq!(klar(&svar[2].utfall).b.antal, 0);
    assert!(svar[2].varningar[0].sv.contains("inga filer"));
    let lage = styrning.lage();
    assert_eq!((lage.par, lage.antal_par), (3, 3));
}

#[test]
fn overlapp_ger_varning() {
    let (app, a) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("inre/bild.jpg", BILD_1, AR_2010);
    let p = profil(
        "Prov",
        vec![par(a.rot(), a.rot()), par(a.rot(), &a.rot().join("inre"))],
    );
    let svar = kor(&p, &[], &lager(&app), None, &Styrning::default());
    assert!(svar[0].varningar[0].sv.contains("Samma mapp"));
    assert!(svar[1].varningar[0].sv.contains("inuti"));
}

#[test]
fn avbryt_ger_inget_delresultat() {
    let (app, a, b) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.jpg", BILD_1, AR_2010);
    let styrning = Styrning::default();
    styrning.avbryt();
    let p = profil("Prov", vec![par(a.rot(), b.rot()); 2]);
    let svar = kor(&p, &[], &lager(&app), None, &styrning);
    assert!(svar.iter().all(|r| matches!(r.utfall, Utfall::Avbruten)));
}

/// `BILDSYNK_DELNING` är en delad mapp på den här datorn, som en NAS.
#[cfg(windows)]
#[test]
fn delade_mappar_pa_en_nas_visas() {
    let app = Lager::ny("finns inte".into());
    let fel = valj(r"\\min-nas", &[], &app).unwrap_err();
    assert!(fel.sv.contains("delade mapparna på min-nas"), "{}", fel.sv);
    let Ok(delning) = std::env::var("BILDSYNK_DELNING") else {
        assert!(std::env::var_os("CI").is_none(), "BILDSYNK_DELNING saknas");
        return;
    };
    let (server, _) = delning.rsplit_once('\\').unwrap();
    let visning = visa(server).unwrap();
    assert_eq!((&*visning.sokvag, &visning.upp), (server, &None));
    assert!(
        visning.mappar.iter().any(|m| m.sokvag == delning),
        "{visning:?}"
    );
    assert!(visning.mappar.iter().all(|m| !m.namn.ends_with('$')));
    // Upp från delningen leder tillbaka till listan.
    assert_eq!(visa(&delning).unwrap().upp.as_deref(), Some(server));
    assert!(visa(r"\\finns-inte-bildsynk").is_err());
}

/// Varje fil räknas exakt en gång, på varje sida.
#[test]
fn datamangderna_gar_ihop() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    for i in 0..12 {
        a.skriv(&format!(r"Gammal\{i}.txt"), &vec![b'x'; 100 + i], AR_2010);
        b.skriv(&format!(r"Ny\{i}.txt"), &vec![b'x'; 100 + i], AR_2010);
    }
    a.skriv("lika.txt", b"lika", AR_2010)
        .skriv("olika.txt", b"ett", AR_2010)
        .skriv("datum.txt", b"samma", AR_2010)
        .skriv("bara a.txt", b"0123456789", AR_2010)
        .skriv(r"#recycle\inre\bort.txt", b"bort", AR_2010);
    b.skriv("lika.txt", b"lika", AR_2010)
        .skriv("olika.txt", b"tre och", AR_2010)
        .skriv("datum.txt", b"samma", AR_2025)
        .skriv("bara b.txt", b"01234", AR_2010);
    let svar = kor(
        &Profil {
            namn: "Prov".to_owned(),
            par: vec![par(a.rot(), b.rot())],
            filter: Vec::new(),
            scheman: Vec::new(),
        },
        &[],
        &Lager::ny(Testmapp::ny().rot().join("app")),
        None,
        &Styrning::default(),
    );
    let Utfall::Klar(s) = &svar[0].utfall else {
        panic!("{:?}", svar[0].utfall);
    };
    let m = &s.mangder;
    // Samma filer i en annan mapp är inte lika. De finns bara på sin sida.
    let gammal = (0..12).map(|i| 100 + i).sum::<u64>();
    assert_eq!((s.bara_pa_a, s.bara_pa_b), (13, 13));
    assert_eq!(m.innehall, [3, 7]);
    assert_eq!(m.bara_datum, [5, 5]);
    assert_eq!(
        (m.bara_pa_a, m.bara_pa_b),
        ([10 + gammal, 0], [0, 5 + gammal])
    );
    // Resten är filen som ser likadan ut.
    assert_eq!(s.a.storlek, 3 + 5 + 10 + gammal + 4);
    assert_eq!(s.b.storlek, 7 + 5 + 5 + gammal + 4);
    // Papperskorgen på en NAS döljs även utan filter.
    let dold = &s.a.dolda[0];
    assert_eq!(
        (&*dold.monster, dold.filer, dold.mappar),
        ("#recycle", 1, 1)
    );
}
