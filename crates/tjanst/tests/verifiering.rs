//! Verifieringen: vad som läses, vad som sparas och vad den varnar för.

use std::collections::BTreeMap;

use testdata::{Testmapp, AR_2010, AR_2025};
use tjanst::korning::{kor, Styrning as Jamforstyrning, Utfall};
use tjanst::lager::Lager;
use tjanst::profil::{Mapp, Mappar, Profil};
use tjanst::verifiering::{tidigare, verifiera, Resultat, Slag, Styrning};

struct Prov {
    a: Testmapp,
    b: Testmapp,
    _app: Testmapp,
    lager: Lager,
    profil: Profil,
}

impl Prov {
    fn ny() -> Self {
        let (a, b, app) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
        let mapp = |mapp: &Testmapp| Mapp {
            sokvag: mapp.rot().display().to_string(),
            volym: None,
        };
        let profil = Profil {
            namn: "Prov".to_owned(),
            par: vec![Mappar {
                a: mapp(&a),
                b: mapp(&b),
                urval: BTreeMap::new(),
            }],
            ..Profil::ny()
        };
        Self {
            lager: Lager::ny(app.rot().join("se.bildsynk.app")),
            a,
            b,
            _app: app,
            profil,
        }
    }

    fn bada(&self, namn: &str, data: &[u8]) -> &Self {
        self.a.skriv(namn, data, AR_2010);
        self.b.skriv(namn, data, AR_2010);
        self
    }

    /// Mapparna är oförändrade efteråt.
    fn verifiera(&self) -> Resultat {
        let fore = (self.a.avbild(), self.b.avbild());
        let svar = self.bara_verifiera();
        assert!(fore == (self.a.avbild(), self.b.avbild()));
        svar
    }

    fn bara_verifiera(&self) -> Resultat {
        let svar = verifiera(
            &self.profil,
            0,
            &[],
            &self.lager,
            false,
            &Styrning::default(),
        );
        svar.unwrap().unwrap()
    }

    /// Antalet rader som skiljer när mapparna jämförs.
    fn skiljer(&self) -> usize {
        let svar = kor(
            &self.profil,
            &[],
            &self.lager,
            None,
            &Jamforstyrning::default(),
        );
        match &svar[0].utfall {
            Utfall::Klar(s) => s.rader.len(),
            annat => panic!("{annat:?}"),
        }
    }
}

fn fynden(resultat: &Resultat) -> Vec<(Slag, [bool; 2], &str)> {
    (resultat.fynd.iter())
        .map(|fynd| (fynd.slag, fynd.sidor, &*fynd.sokvag))
        .collect()
}

#[test]
fn en_skadad_fil_hittas_och_forsvinner_nar_den_ar_hel() {
    let p = Prov::ny();
    let stor = vec![7; 3 * (1 << 20) + 5];
    p.bada("bild.jpg", b"hel")
        .bada(r"Öland\stor.nef", &stor)
        .bada("jamn.bin", &stor[..8192])
        .bada("tom.txt", b"");
    p.a.skriv("bara.jpg", b"ensam", AR_2010);
    let forsta = p.verifiera();
    assert_eq!(fynden(&forsta), []);
    assert_eq!((forsta.lika, forsta.ensamma, forsta.skiljer), (4, 1, 0));
    assert_eq!((forsta.sidor[0].filer, forsta.sidor[0].som_forut), (5, 0));
    let forut = tidigare(&p.profil, 0, &[], &p.lager).unwrap();
    assert!(forut.klar.is_some() && forut.paborjad.is_none());

    // Samma storlek och tid, men ett annat innehåll.
    p.b.skriv("bild.jpg", b"hEl", AR_2010);
    assert_eq!(p.skiljer(), 1, "bara filen som saknas i målet");
    for _ in 0..2 {
        // Varningen kommer tills filen är hel igen.
        let svar = p.verifiera();
        let skadad = (Slag::Skadad, [false, true], "bild.jpg");
        assert_eq!(fynden(&svar), [skadad]);
        assert_eq!((svar.lika, svar.sidor[1].som_forut), (3, 3));
        assert_eq!(svar.sidor[0].som_forut, 5);
    }
    // Nu syns den i jämförelsen, så att den hela versionen kan kopieras.
    assert_eq!(p.skiljer(), 2);
    p.b.skriv("bild.jpg", b"hel", AR_2010);
    assert_eq!(p.skiljer(), 1);
    assert_eq!(fynden(&p.verifiera()), []);
}

#[test]
fn en_andrad_fil_ar_inte_skadad_och_gar_att_godkanna() {
    let p = Prov::ny();
    p.bada("ny tid.jpg", b"ett").bada("samma tid.jpg", b"ett");
    p.bada("bada.jpg", b"ett");
    p.a.skriv("olika.jpg", b"ett", AR_2010);
    p.b.skriv("olika.jpg", b"tva", AR_2010);
    p.a.skriv("skiljer.jpg", b"ett", AR_2010);
    p.b.skriv("skiljer.jpg", b"tva", AR_2025);
    let svar = p.verifiera();
    let olika = (Slag::Olika, [true, true], "olika.jpg");
    assert_eq!((fynden(&svar), svar.skiljer), (vec![olika], 1));
    // Båda versionerna går att välja mellan i jämförelsen.
    assert_eq!(p.skiljer(), 2);
    svar.godkann(&p.lager, 0).unwrap();
    assert_eq!(p.skiljer(), 1);

    p.a.skriv("ny tid.jpg", b"tva", AR_2025)
        .skriv("samma tid.jpg", b"tva", AR_2010);
    p.bada("bada.jpg", b"tva");
    let svar = p.verifiera();
    let vantat = [
        (Slag::Skadad, [true, true], "bada.jpg"),
        (Slag::Skadad, [true, false], "samma tid.jpg"),
        olika,
    ];
    assert_eq!(fynden(&svar), vantat);
    assert!(svar.fynd[0].vad.sv.contains("på samma sätt"));
    svar.godkann(&p.lager, 0).unwrap();
    svar.godkann(&p.lager, 1).unwrap();
    // Utan spår av vilken som är ändrad är de bara olika.
    let svar = p.verifiera();
    let nu = (Slag::Olika, [true, true], "samma tid.jpg");
    assert_eq!(fynden(&svar), [olika, nu]);
}

#[test]
fn en_avbruten_verifiering_fortsatter_dar_den_slutade() {
    let p = Prov::ny();
    for nr in 0..30 {
        p.bada(&format!("{nr}.jpg"), &vec![nr; 200_000]);
    }
    let styrning = Styrning::default();
    let halva = std::thread::scope(|trad| {
        trad.spawn(|| loop {
            let lasta = (styrning.lage().sidor).map_or(0, |[a, b]| a.filer + b.filer);
            if lasta >= 5 {
                styrning.avbryt();
                return;
            }
            std::thread::yield_now();
        });
        verifiera(&p.profil, 0, &[], &p.lager, false, &styrning).unwrap()
    });
    assert!(halva.is_none(), "hann bli klar");
    let forut = tidigare(&p.profil, 0, &[], &p.lager).unwrap();
    let (_, antal) = forut.paborjad.unwrap();
    assert!(forut.klar.is_none() && (5..60).contains(&antal), "{antal}");

    let styrning = Styrning::default();
    let svar = verifiera(&p.profil, 0, &[], &p.lager, false, &styrning);
    let svar = svar.unwrap().unwrap();
    assert_eq!((svar.lika, svar.antal_fynd), (30, 0));
    let [a, b] = styrning.lage().sidor.unwrap();
    assert_eq!(a.filer + b.filer, 60 - antal as u64);
    assert_eq!((a.last, b.last), (a.att_lasa, b.att_lasa));
    let forut = tidigare(&p.profil, 0, &[], &p.lager).unwrap();
    assert!(forut.klar.is_some() && forut.paborjad.is_none());
}

#[test]
fn det_som_inte_gar_att_lasa_eller_jamfora_sags() {
    let p = Prov::ny();
    p.bada("last.jpg", b"ett").bada("bra.jpg", b"ett");
    let _last = p.b.las_fast("last.jpg");
    let svar = p.bara_verifiera();
    assert_eq!(fynden(&svar), [(Slag::Olast, [false, true], "last.jpg")]);
    assert_eq!((svar.lika, svar.ensamma), (1, 0));

    let mut samma = p.profil.clone();
    samma.par[0].b = samma.par[0].a.clone();
    let fel = verifiera(&samma, 0, &[], &p.lager, false, &Styrning::default()).unwrap_err();
    assert!(fel.sv.contains("samma mapp"), "{}", fel.sv);
    let mut borta = p.profil.clone();
    borta.par[0].b.sokvag.push_str("finns inte");
    assert!(verifiera(&borta, 0, &[], &p.lager, false, &Styrning::default()).is_err());
}
