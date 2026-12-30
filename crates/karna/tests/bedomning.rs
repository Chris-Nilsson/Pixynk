//! Etapp 3: fotodatum, varningar och förslag. Innehåller testfall 1 och
//! RAW-delen av testfall 5.
//!
//! RAW-testerna kör det riktiga ExifTool. `BILDSYNK_EXIFTOOL` pekar ut mappen.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use karna::bild::{Radata, Radatafel, Radatalasare};
use karna::compare::{jamfor, Avbrott, Forlopp, Jamford, Resultat, Sida, Skillnad, Villkor};
use karna::datum::{Fotodatum, Orimlig};
use karna::exiftool::Exiftool;
use karna::filter::Filter;
use karna::judge::{Forslag, Osakert, Skal, Varning};
use karna::kalla::{Lasfel, Tid};
use karna::urval::Urval;
use testdata::{crw, med_fotodatum, tiff_raw, Testmapp, AR_2010, AR_2025, AR_2084, BILD_1, BILD_2};

const OGILTIGT: &str = "2000.01.01  00:00:00";
const RATT: &str = "2006:07:28 18:00:00";

fn nu() -> Tid {
    let sedan_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    Tid((sedan_1970.as_secs() + 11_644_473_600) * Tid::SEKUND)
}

fn kor(a: &Testmapp, b: &Testmapp, radata: Option<&dyn Radatalasare>) -> Resultat {
    let fore = (a.avbild(), b.avbild());
    let villkor = Villkor {
        filter: &Filter::default(),
        urval: &Urval::default(),
        radata,
        nu: nu(),
        olika_diskar: true,
        minne: None,
        misstankt: None,
    };
    let resultat = jamfor(&a.kalla(), &b.kalla(), &villkor, &|_| true).unwrap();
    assert!(fore == (a.avbild(), b.avbild()), "testmapparna har ändrats");
    resultat
}

/// Jämför en enda fil som finns på båda sidor.
fn jamfor_fil(sokvag: &str, a: (&[u8], u64), b: (&[u8], u64)) -> Jamford {
    let (mapp_a, mapp_b) = (Testmapp::ny(), Testmapp::ny());
    mapp_a.skriv(sokvag, a.0, a.1);
    mapp_b.skriv(sokvag, b.0, b.1);
    let mut r = kor(&mapp_a, &mapp_b, Some(&exiftool()));
    assert_eq!(r.skillnader.len(), 1);
    r.skillnader.remove(0)
}

fn exiftool() -> Exiftool {
    let mapp = std::env::var_os("BILDSYNK_EXIFTOOL").expect("BILDSYNK_EXIFTOOL saknas");
    Exiftool::i(Path::new(&mapp)).expect("exiftool.exe saknas i BILDSYNK_EXIFTOOL")
}

/// De elva SNC-bilderna: ogiltigt fotodatum och år 2084 på A, giltigt på B.
#[test]
fn testfall_1_snc_bilderna() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    for nummer in 19385..=19395 {
        let fil = format!("2006\\2006-07-28_30\\SNC{nummer}.JPG");
        a.skriv(&fil, &med_fotodatum(BILD_1, OGILTIGT), AR_2084);
        b.skriv(&fil, &med_fotodatum(BILD_1, RATT), AR_2025);
    }
    let r = kor(&a, &b, None);
    assert_eq!(r.skillnader.len(), 11);
    for j in &r.skillnader {
        assert_eq!(j.skillnad, Skillnad::BaraBildinformation);
        assert_eq!(
            j.bedomning.varningar,
            [
                Varning::GiltigtFotodatumBaraPa(Sida::B),
                Varning::Fotodatum(Sida::A, Fotodatum::Ogiltigt(OGILTIGT.to_owned())),
                Varning::Andringstid(Sida::A, Orimlig::Framtid),
            ]
        );
        assert_eq!(
            j.bedomning.forslag,
            Forslag::Bast(
                Sida::B,
                Skal::GiltigtFotodatum {
                    mappen_stammer: true
                }
            )
        );
    }
    assert_eq!((r.a.orimlig_tid.len(), r.b.orimlig_tid.len()), (11, 0));
}

/// Ingen sida är originalet: samma fall spegelvänt ger det spegelvända svaret.
#[test]
fn forslaget_beror_inte_pa_sidan() {
    let fel = med_fotodatum(BILD_1, OGILTIGT);
    let ratt = med_fotodatum(BILD_1, RATT);
    let j = jamfor_fil("bild.jpg", (&ratt, AR_2025), (&fel, AR_2084));
    let skal = Skal::GiltigtFotodatum {
        mappen_stammer: false,
    };
    assert_eq!(j.bedomning.forslag, Forslag::Bast(Sida::A, skal));
}

#[test]
fn andringsdatum_avgor_aldrig() {
    // Samma innehåll.
    let j = jamfor_fil("bild.jpg", (BILD_1, AR_2084), (BILD_1, AR_2010));
    assert_eq!(
        j.bedomning.forslag,
        Forslag::KanInteAvgoras(Osakert::LikaInnehall)
    );
    assert_eq!(
        j.bedomning.varningar,
        [Varning::Andringstid(Sida::A, Orimlig::Framtid)]
    );
    // Samma fotodatum men annan bildinformation.
    let bild = med_fotodatum(BILD_1, RATT);
    let mut andrad = bild.clone();
    andrad.splice(2..2, *b"\xFF\xFE\0\x05hej");
    let j = jamfor_fil("bild.jpg", (&bild, AR_2084), (&andrad, AR_2010));
    assert_eq!(j.skillnad, Skillnad::BaraBildinformation);
    assert_eq!(
        j.bedomning.forslag,
        Forslag::KanInteAvgoras(Osakert::SammaFotodatum)
    );
}

#[test]
fn olika_bilder_far_inget_forslag() {
    let j = jamfor_fil(
        "bild.jpg",
        (&med_fotodatum(BILD_1, OGILTIGT), AR_2010),
        (&med_fotodatum(BILD_2, RATT), AR_2010),
    );
    assert_eq!(
        j.bedomning.varningar[0],
        Varning::GiltigtFotodatumBaraPa(Sida::B)
    );
    assert_eq!(
        j.bedomning.forslag,
        Forslag::KanInteAvgoras(Osakert::BildernaSkiljer)
    );
}

#[test]
fn hel_bild_foreslas_framfor_trasig() {
    let hel = med_fotodatum(BILD_1, RATT);
    let halv = &hel[..hel.len() - 50];
    let j = jamfor_fil("bild.jpg", (&hel, AR_2010), (halv, AR_2025));
    assert_eq!(j.bedomning.forslag, Forslag::Bast(Sida::A, Skal::HelBild));
    // Den hela saknar datumet som finns i den trasiga: då är det osäkert.
    let j = jamfor_fil("bild.jpg", (BILD_1, AR_2010), (halv, AR_2025));
    assert_eq!(
        j.bedomning.forslag,
        Forslag::KanInteAvgoras(Osakert::BildernaSkiljer)
    );
}

#[test]
fn mappens_datum_vags_in() {
    let ratt = med_fotodatum(BILD_1, RATT);
    let annat = med_fotodatum(BILD_1, "2011:03:01 12:00:00");
    let i_mappen = "2006-07-28_30 Resa\\bild.jpg";
    let j = jamfor_fil(i_mappen, (&annat, AR_2010), (&ratt, AR_2025));
    assert!(matches!(
        j.bedomning.varningar[..],
        [Varning::AvvikerFranMapp(Sida::A, _)]
    ));
    assert_eq!(
        j.bedomning.forslag,
        Forslag::Bast(Sida::B, Skal::FotodatumStammerMedMapp)
    );
    let j = jamfor_fil("Resa\\bild.jpg", (&annat, AR_2010), (&ratt, AR_2025));
    assert_eq!(
        j.bedomning.forslag,
        Forslag::KanInteAvgoras(Osakert::OlikaFotodatum)
    );
    // Det enda giltiga datumet stämmer inte med mappen.
    let j = jamfor_fil(i_mappen, (&annat, AR_2010), (BILD_1, AR_2010));
    assert_eq!(
        j.bedomning.forslag,
        Forslag::KanInteAvgoras(Osakert::FotodatumAvvikerFranMapp)
    );
}

#[test]
fn testfall_5_raw() {
    let (data_1, data_2) = (&[7u8; 64][..], &[9u8; 64][..]);
    for (namn, fel, ratt, annan) in [
        (
            "2006-07-28\\bild.nef",
            tiff_raw(OGILTIGT, data_1),
            tiff_raw(RATT, data_1),
            tiff_raw(RATT, data_2),
        ),
        // CRW lagrar datumet som ett tal, så det kan bara saknas eller vara fel.
        (
            "2006-07-28\\bild.CRW",
            crw(0, data_1),
            crw(1_154_109_600, data_1),
            crw(1_154_109_600, data_2),
        ),
    ] {
        let j = jamfor_fil(namn, (&fel, AR_2084), (&ratt, AR_2025));
        assert_eq!(j.skillnad, Skillnad::BaraBildinformation, "{namn}");
        assert!(j.bild.unwrap()[1].fotodatum.giltigt().is_some(), "{namn}");
        assert_eq!(
            j.bedomning.forslag,
            Forslag::Bast(
                Sida::B,
                Skal::GiltigtFotodatum {
                    mappen_stammer: true
                }
            ),
            "{namn}"
        );
        let j = jamfor_fil(namn, (&ratt, AR_2025), (&annan, AR_2010));
        assert_eq!(j.skillnad, Skillnad::Innehall { trasig: vec![] }, "{namn}");
    }
}

#[test]
fn raw_som_inte_gar_att_tolka() {
    let j = jamfor_fil("bild.nef", (b"skrap", AR_2010), (b"annat skrap", AR_2025));
    assert!(matches!(j.skillnad, Skillnad::OkandBilddata { .. }));
    assert_eq!(
        j.bedomning.forslag,
        Forslag::KanInteAvgoras(Osakert::OkandBilddata)
    );
}

#[test]
fn utan_exiftool_pastas_inget_om_raw() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.nef", &tiff_raw(RATT, b"ett"), AR_2010);
    b.skriv("bild.nef", &tiff_raw(RATT, b"annat"), AR_2010);
    let r = kor(&a, &b, None);
    assert!(matches!(
        r.skillnader[0].skillnad,
        Skillnad::OkandBilddata { .. }
    ));
    assert!(Exiftool::i(a.rot()).is_none());
}

/// Större än rören mellan programmen, och avbrott mitt i.
#[test]
fn stor_raw_och_avbrott() {
    let data = vec![5u8; 6_000_000];
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.nef", &tiff_raw(OGILTIGT, &data), AR_2010);
    b.skriv("bild.nef", &tiff_raw(RATT, &data), AR_2010);
    let exiftool = exiftool();
    let r = kor(&a, &b, Some(&exiftool));
    assert_eq!(r.skillnader[0].skillnad, Skillnad::BaraBildinformation);

    let villkor = Villkor {
        filter: &Filter::default(),
        urval: &Urval::default(),
        radata: Some(&exiftool),
        nu: nu(),
        olika_diskar: true,
        minne: None,
        misstankt: None,
    };
    let anrop = std::sync::atomic::AtomicUsize::new(0);
    let svar = jamfor(&a.kalla(), &b.kalla(), &villkor, &|f| {
        !matches!(f, Forlopp::Jamfor { .. })
            || anrop.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 5
    });
    assert!(matches!(svar, Err(Avbrott::Avbruten)), "{svar:?}");
}

struct Trasigt;

impl Radatalasare for Trasigt {
    fn las(&self, _: &mut dyn Read, _: &dyn Fn() -> bool) -> Result<Radata, Radatafel> {
        Err(Radatafel::Program(Lasfel::ny("trasigt", "broken")))
    }
}

#[test]
fn trasigt_exiftool_stoppar_inte_jamforelsen() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    a.skriv("bild.nef", b"ett", AR_2010);
    b.skriv("bild.nef", b"annat", AR_2010);
    let r = kor(&a, &b, Some(&Trasigt));
    let orsak = Lasfel::ny("trasigt", "broken");
    assert_eq!(r.skillnader[0].skillnad, Skillnad::OkandBilddata { orsak });
}

#[test]
fn manga_filer_pa_bara_en_sida_samlas_per_mapp() {
    let (a, b) = (Testmapp::ny(), Testmapp::ny());
    b.mapp("2010");
    for i in 0..6 {
        a.skriv(&format!("2010\\Fest\\a{i}.jpg"), BILD_1, AR_2010);
        a.skriv(&format!("2010\\Fest\\Mer\\b{i}.jpg"), BILD_1, AR_2010);
        a.skriv(&format!("2010\\få{i}.jpg"), BILD_1, AR_2010);
    }
    for i in 0..10 {
        b.skriv(&format!("lös{i}.jpg"), BILD_2, AR_2010);
    }
    // En mapp som saknas helt syns även med en enda fil.
    a.skriv("Liten\\c.jpg", BILD_1, AR_2010);
    let r = kor(&a, &b, None);
    let samlingar: Vec<_> = r
        .samlingar
        .iter()
        .map(|s| (s.finns_pa, s.mapp.clone(), s.antal, s.mappen_saknas))
        .collect();
    assert_eq!(
        samlingar,
        [
            (Sida::A, PathBuf::from("2010\\Fest"), 12, true),
            (Sida::A, PathBuf::from("Liten"), 1, true),
            (Sida::B, PathBuf::new(), 10, false),
        ]
    );
}
