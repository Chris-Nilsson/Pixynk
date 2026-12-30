//! Minnet av vilka filer som har funnits på båda sidor.

use std::path::Path;

use karna::plan::{Filuppgift, Planpost, Till};
use testdata::{Testmapp, AR_2010, AR_2025};
use tjanst::korning::{kor, Styrning, Utfall};
use tjanst::lager::Lager;
use tjanst::minne::Kanda;
use tjanst::profil::{Mapp, Mappar, Profil};

struct Prov {
    a: Testmapp,
    b: Testmapp,
    app: Testmapp,
    profil: Profil,
}

impl Prov {
    fn ny() -> Self {
        let (a, b, app) = (Testmapp::ny(), Testmapp::ny(), Testmapp::ny());
        let mapp = |mapp: &Testmapp| Mapp {
            sokvag: mapp.rot().display().to_string(),
            volym: None,
        };
        let par = Mappar {
            a: mapp(&a),
            b: mapp(&b),
            urval: Default::default(),
        };
        let profil = Profil {
            par: vec![par],
            ..Profil::ny()
        };
        Self { a, b, app, profil }
    }

    fn lager(&self) -> Lager {
        Lager::ny(self.app.rot().join("se.bildsynk.app"))
    }

    fn bada(&self, fil: &str, innehall: &str) {
        for sida in [&self.a, &self.b] {
            sida.skriv(fil, innehall.as_bytes(), AR_2010);
        }
    }

    fn kanda(&self) -> Kanda {
        Kanda::las(&self.lager(), &self.profil.par[0]).unwrap()
    }

    /// Vilka av filerna som är kända efter en jämförelse.
    fn jamfor<const N: usize>(&self, filer: [&str; N]) -> [bool; N] {
        let styrning = Styrning::default();
        let par = kor(&self.profil, &[], &self.lager(), None, &styrning);
        assert!(matches!(par[0].utfall, Utfall::Klar(_)), "{par:?}");
        let kanda = self.kanda();
        filer.map(|fil| kanda.har(Path::new(fil)))
    }
}

#[test]
fn en_fil_glomms_forst_nar_den_ar_borta_fran_bada_sidor() {
    let p = Prov::ny();
    p.bada(r"Åre\A.jpg", "a");
    p.a.skriv("ny.jpg", b"ny fil", AR_2010);
    p.a.skriv("skiljer.jpg", b"ett", AR_2010);
    p.b.skriv("skiljer.jpg", b"annat", AR_2025);
    let filer = [r"åre\a.JPG", "ny.jpg", "skiljer.jpg"];
    assert_eq!(p.jamfor(filer), [true, false, true]);
    p.b.ta_bort(r"Åre\A.jpg");
    for _ in 0..2 {
        assert_eq!(p.jamfor(filer), [true, false, true]);
    }
    p.a.ta_bort(r"Åre\A.jpg");
    assert_eq!(p.jamfor(filer), [false, false, true]);
    assert_eq!(p.kanda().antal(), 1);
}

#[test]
fn en_flyttad_fil_ar_kand_pa_sin_gamla_plats() {
    let p = Prov::ny();
    p.bada("bild.jpg", "samma bild");
    let filer = ["bild.jpg", r"ny mapp\bild.jpg"];
    assert_eq!(p.jamfor(filer), [true, false]);
    p.b.ta_bort("bild.jpg");
    p.b.skriv(r"ny mapp\bild.jpg", b"samma bild", AR_2010);
    assert_eq!(p.jamfor(filer), [true, false]);
}

#[test]
fn bortvalda_och_dolda_filer_glomms_inte() {
    let mut p = Prov::ny();
    p.bada(r"2010\a.jpg", "a");
    p.bada(r"2011\b.jpg", "bb");
    p.bada("c.psd", "ccc");
    let filer = [r"2010\a.jpg", r"2011\b.jpg", "c.psd"];
    assert_eq!(p.jamfor(filer), [true; 3]);
    // Mappen är inte med den här gången, och inte heller .psd.
    p.profil.par[0].urval.insert("2010".to_owned(), false);
    p.profil.filter.push("*.psd".to_owned());
    assert_eq!(p.jamfor(filer), [true; 3]);
    p.profil.par[0].urval.clear();
    p.profil.filter.pop();
    p.a.ta_bort(r"2010\a.jpg");
    assert_eq!(p.jamfor(filer), [true; 3]);
}

#[test]
fn varje_par_av_mappar_har_sitt_eget_minne() {
    let p = Prov::ny();
    p.bada("a.jpg", "a");
    assert_eq!(p.jamfor(["a.jpg"]), [true]);
    let mut andra = p.profil.par[0].clone();
    std::mem::swap(&mut andra.a, &mut andra.b);
    assert_eq!(Kanda::las(&p.lager(), &andra).unwrap().antal(), 0);
    let mut disk = p.profil.par[0].clone();
    disk.b.volym = Some(7);
    assert_eq!(Kanda::las(&p.lager(), &disk).unwrap().antal(), 0);
    let mut kanda = p.kanda();
    let post = |sokvag: &str, mapp| Planpost {
        sokvag: sokvag.to_owned(),
        till: Till::Malet,
        fil: Filuppgift {
            storlek: 3,
            andrad: 7,
        },
        ersatter: None,
        mapp,
    };
    let nya = [post(r"2010\Ö.jpg", false), post("Tom", true)];
    kanda.lagg(&p.lager(), &nya).unwrap();
    let kanda = p.kanda();
    assert_eq!(kanda.antal(), 2);
    assert!(kanda.tillstand(Path::new(r"2010\ö.JPG")).is_some());
    assert!(["2010", "tom"].map(|m| kanda.har_mapp(Path::new(m))) == [true; 2]);
    assert!(!kanda.har_mapp(Path::new("")));
}

#[test]
fn tomma_mappar_och_tillstandet_ar_kvar_tills_de_ar_borta_pa_bada_sidor() {
    let p = Prov::ny();
    p.bada("a.jpg", "a");
    p.a.mapp(r"Familj\Höst");
    p.b.mapp(r"Familj\Höst");
    p.jamfor([]);
    let host = Path::new(r"Familj\Höst");
    assert!(p.kanda().har_mapp(host));
    let fore = p.kanda().tillstand(Path::new("a.jpg")).unwrap();
    // Ändras filen finns det gamla tillståndet kvar.
    p.a.skriv("a.jpg", b"ny", AR_2025);
    p.b.ta_bort_mapp(r"Familj\Höst");
    p.jamfor([]);
    assert!(p.kanda().har_mapp(host));
    assert_eq!(p.kanda().tillstand(Path::new("a.jpg")), Some(fore));
    p.a.ta_bort_mapp(r"Familj\Höst");
    p.jamfor([]);
    assert!(!p.kanda().har_mapp(host) && p.kanda().har_mapp(Path::new("Familj")));
}

#[test]
fn minnet_fran_0_12_2_foljer_med() {
    let p = Prov::ny();
    let namn = p.kanda().namn().to_owned();
    let gammalt = "bildsynk 1\n2010\\a.jpg\nb.jpg\n".as_bytes();
    p.app
        .skriv(&format!(r"se.bildsynk.app\{namn}"), gammalt, AR_2025);
    let kanda = p.kanda();
    let fil = Path::new(r"2010\A.jpg");
    assert!(kanda.antal() == 2 && kanda.har(fil) && kanda.tillstand(fil).is_none());
}
