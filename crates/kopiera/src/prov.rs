//! Prov med riktiga rclone och påhittade filer. `BILDSYNK_RCLONE` är mappen
//! med `rclone.exe`.

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use karna::filter::{ny_papperskorg, UNDANLAGT};
use karna::kalla::{Diskkalla, Lasfel, Typ};
use karna::plan::{Filuppgift, Plan, Planpost, Rot, Till};
use testdata::{nativ, Testmapp, AR_2010, AR_2025};

use crate::prov_papperskorg::villkor;
use crate::rapport::{self, Lage};
use crate::{kontrollera, Framsteg, Granser, Hinder, Rapport, Rclone, Villkor};

/// Namnet som en ny papperskorg får, efter språket i Windows.
static KORG: std::sync::LazyLock<&str> = std::sync::LazyLock::new(ny_papperskorg);

/// En egen mapp med Källa, Mål och loggar, som på en riktig disk.
pub(crate) struct Prov {
    pub mapp: Testmapp,
    /// Allt som kopieringen har berättat.
    framsteg: RefCell<Vec<Framsteg>>,
}

impl Prov {
    pub fn ny() -> Self {
        let mapp = Testmapp::ny();
        mapp.mapp("Källa");
        mapp.mapp("Mål");
        Self {
            mapp,
            framsteg: RefCell::default(),
        }
    }

    pub fn rot(&self, sida: &str) -> PathBuf {
        self.mapp.kalla().vanlig_sokvag(Path::new(&nativ(sida)))
    }

    pub fn granser(&self) -> Granser {
        Granser::prov(&self.rot("Arkiv"))
    }

    pub fn uppgift(&self, sida: &str, fil: &str) -> Option<Filuppgift> {
        match self.mapp.kalla().uppgift(&Path::new(sida).join(nativ(fil))) {
            Ok(Some(Typ::Fil {
                storlek, andrad, ..
            })) => Some(Filuppgift {
                storlek,
                andrad: andrad.0,
            }),
            _ => None,
        }
    }

    /// Som Pixynk skriver planen: hur filerna ser ut just nu.
    pub fn plan(&self, filer: &[(&str, Till)]) -> Plan {
        let rot = |sida: &str| Rot {
            sokvag: self.rot(sida).display().to_string(),
            volym: Diskkalla::ny(&self.rot(sida)).unwrap().volym(),
        };
        let poster = filer.iter().map(|&(fil, till)| {
            let (fran, mot) = match till {
                Till::Malet => ("Källa", "Mål"),
                Till::Kallan => ("Mål", "Källa"),
            };
            Planpost {
                sokvag: nativ(fil),
                till,
                fil: self.uppgift(fran, fil).unwrap_or(Filuppgift {
                    storlek: 0,
                    andrad: 0,
                }),
                ersatter: self.uppgift(mot, fil),
                mapp: false,
            }
        });
        Plan {
            kalla: rot("Källa"),
            mal: rot("Mål"),
            poster: poster.collect(),
        }
    }

    pub fn kor(&self, plan: Plan) -> Result<Rapport, Vec<Hinder>> {
        self.kor_med(plan, &|_| true)
    }

    pub fn kor_med(
        &self,
        plan: Plan,
        fortsatt: &dyn Fn(u64) -> bool,
    ) -> Result<Rapport, Vec<Hinder>> {
        let rclone = rclone();
        kontrollera(plan, &self.granser(), &villkor())?
            .provkor(&rclone)?
            .kopiera(&rclone, &self.rot("logg"), &|framsteg| {
                let svar = match framsteg {
                    Framsteg::Kopierar { byte, .. } => fortsatt(byte),
                    _ => true,
                };
                self.framsteg.borrow_mut().push(framsteg);
                svar
            })
    }

    pub fn las(&self, fil: &str) -> Option<Vec<u8>> {
        fs::read(self.mapp.rot().join(nativ(fil))).ok()
    }

    pub fn nekas(&self, plan: Plan, orsak: &str) {
        let fore = self.mapp.avbild();
        let hinder = self.kor(plan).unwrap_err();
        assert!(hinder[0].orsak.sv.contains(orsak), "{hinder:?}");
        let efter = self.mapp.avbild();
        let andrat: Vec<_> = (fore.iter().chain(&efter))
            .filter(|(plats, varde)| {
                fore.get(*plats) != Some(varde) || efter.get(*plats) != Some(varde)
            })
            // En nätverksmapp visar en nyss skriven rapport först med datorns
            // tid och sedan med serverns. Rapporternas innehåll jämförs ändå.
            .filter(|(plats, (_, innehall))| {
                let logg = plats
                    .strip_prefix(self.mapp.rot())
                    .is_ok_and(|p| p.starts_with("logg"));
                let samma =
                    |avbild: &testdata::Avbild| avbild.get(*plats).map(|v| &v.1) == Some(innehall);
                !logg || !samma(&fore) || !samma(&efter)
            })
            .map(|(plats, (tid, _))| (plats, tid))
            .collect();
        assert!(
            andrat.is_empty(),
            "något ändrades trots stoppet: {andrat:?}"
        );
    }
}

pub(crate) fn natverk(natverk: [bool; 2]) -> Villkor {
    Villkor {
        natverk,
        ..Villkor::default()
    }
}

pub(crate) fn rclone() -> Rclone {
    let mapp = std::env::var_os("BILDSYNK_RCLONE").expect("BILDSYNK_RCLONE saknas");
    Rclone::i(Path::new(&mapp)).unwrap()
}

fn kopierad(fil: &rapport::Fil) -> bool {
    fil.utfall.as_ref().is_some_and(|u| u.fel.is_none())
}

pub(crate) fn undanlagd(fil: &rapport::Fil) -> Option<&Path> {
    fil.utfall.as_ref()?.undanlagd.as_deref().map(Path::new)
}

pub(crate) fn allt_klart(rapport: &Rapport) {
    assert!(rapport.meddelanden.is_empty(), "{rapport:?}");
    assert_eq!(rapport.lage, Lage::Klar);
    for fil in &rapport.filer {
        assert!(kopierad(fil), "{fil:?}");
    }
}

#[test]
fn kopierar_at_bada_hallen_och_ror_inget_annat() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\2010\ny å.jpg", b"ny", AR_2010)
        .skriv(r"Källa\2010\inte vald.jpg", b"a", AR_2010)
        .skriv(r"Mål\2025\bara här.jpg", b"mal", AR_2025)
        .skriv(r"Mål\kvar.jpg", b"kvar", AR_2010);
    let fore = p.mapp.avbild();
    let rapport = p
        .kor(p.plan(&[
            (r"2010\ny å.jpg", Till::Malet),
            (r"2025\bara här.jpg", Till::Kallan),
        ]))
        .unwrap();
    allt_klart(&rapport);
    assert_eq!(p.las(r"Mål\2010\ny å.jpg").as_deref(), Some(&b"ny"[..]));
    assert_eq!(
        p.las(r"Källa\2025\bara här.jpg").as_deref(),
        Some(&b"mal"[..])
    );
    // Ändringsdatumet följer med.
    assert_eq!(
        p.uppgift("Mål", r"2010\ny å.jpg"),
        p.uppgift("Källa", r"2010\ny å.jpg")
    );
    let efter = p.mapp.avbild();
    for (fil, innehall) in &fore {
        if fil.is_file() {
            assert_eq!(efter.get(fil), Some(innehall), "{fil:?}");
        }
    }
    let nya: Vec<_> = efter
        .keys()
        .filter(|f| f.is_file() && !fore.contains_key(*f))
        .collect();
    assert_eq!(nya.len(), 3, "två kopior och en rapport: {nya:?}");
    assert!(!p.rot(*KORG).exists());
}

#[test]
fn ersatt_fil_laggs_undan() {
    let p = Prov::ny();
    // Samma storlek och tid, men olika innehåll.
    p.mapp
        .skriv(r"Källa\m\bild.tif", b"ny version", AR_2010)
        .skriv(r"Mål\m\bild.tif", b"gammal ver", AR_2010);
    let rapport = p.kor(p.plan(&[(r"m\bild.tif", Till::Malet)])).unwrap();
    allt_klart(&rapport);
    assert_eq!(
        p.las(r"Mål\m\bild.tif").as_deref(),
        Some(&b"ny version"[..])
    );
    assert_eq!(
        p.las(r"Källa\m\bild.tif").as_deref(),
        Some(&b"ny version"[..])
    );
    let undan = undanlagd(&rapport.filer[0]).unwrap();
    assert!(undan.starts_with(p.rot(*KORG)), "{undan:?}");
    assert!(undan.ends_with("m/bild.tif"));
    assert_eq!(fs::read(undan).unwrap(), b"gammal ver");
}

#[test]
fn ersatt_fil_med_andra_bokstaver_far_det_nya_namnet() {
    let p = Prov::ny();
    // Redigeringsprogrammet sparade med små bokstäver.
    p.mapp
        .skriv(r"Källa\m\bild.tif", b"svartvit", AR_2025)
        .skriv(r"Mål\m\bild.TIF", b"original", AR_2010);
    let plan = p.plan(&[(r"m\bild.tif", Till::Malet)]);
    assert!(plan.poster[0].ersatter.is_some(), "Windows ser samma fil");
    let rapport = p.kor(plan).unwrap();
    allt_klart(&rapport);
    let namn: Vec<_> = fs::read_dir(p.rot(r"Mål\m"))
        .unwrap()
        .map(|post| post.unwrap().file_name())
        .collect();
    assert_eq!(namn, ["bild.tif"]);
    assert_eq!(p.las(r"Mål\m\bild.tif").as_deref(), Some(&b"svartvit"[..]));
    let undan = undanlagd(&rapport.filer[0]).unwrap();
    assert!(undan.starts_with(p.rot(*KORG)), "{undan:?}");
    assert_eq!(fs::read(undan).unwrap(), b"original");
}

/// En kopia som inte stämmer läggs i papperskorgen, och filen kopieras och
/// verifieras en gång till.
#[test]
fn en_kopia_som_inte_stammer_kopieras_om() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\ny.jpg", b"ratt innehall", AR_2025)
        .skriv(r"Källa\m\byts.jpg", b"ny version", AR_2025)
        .skriv(r"Mål\m\byts.jpg", b"gammal", AR_2010);
    let plan = p.plan(&[("ny.jpg", Till::Malet), (r"m\byts.jpg", Till::Malet)]);
    let rclone = rclone();
    let villkor = Villkor {
        valda: ["Källa".to_owned(), "Mål".to_owned()],
        ..villkor()
    };
    // Kopiorna förstörs första gången de ska verifieras, med samma storlek.
    let forstorda = RefCell::new(Vec::new());
    let rapport = kontrollera(plan, &p.granser(), &villkor)
        .unwrap()
        .provkor(&rclone)
        .unwrap()
        .kopiera(&rclone, &p.rot("logg"), &|framsteg| {
            if let Framsteg::Verifierar { fil: (nr, 0), .. } = framsteg {
                if !forstorda.borrow().contains(&nr) {
                    forstorda.borrow_mut().push(nr);
                    let (fil, fel) = [
                        ("ny.jpg", b"fel innehall!".as_slice()),
                        (r"m\byts.jpg", b"fel versio"),
                    ][nr];
                    p.mapp.skriv(&format!(r"Mål\{fil}"), fel, AR_2025);
                }
            }
            true
        })
        .unwrap();
    assert_eq!(rapport.lage, Lage::Klar);
    assert!(rapport.filer.iter().all(kopierad), "{rapport:?}");
    assert_eq!(p.las(r"Mål\ny.jpg").unwrap(), b"ratt innehall");
    assert_eq!(p.las(r"Mål\m\byts.jpg").unwrap(), b"ny version");
    // Originalet som ersattes ligger där det ska, och de felaktiga kopiorna
    // i en egen mapp.
    let undan = undanlagd(&rapport.filer[1]).unwrap();
    assert_eq!(fs::read(undan).unwrap(), b"gammal");
    let mut i_korgen: Vec<Vec<u8>> = (p.mapp.avbild().into_keys())
        .filter(|fil| fil.is_file() && fil.to_string_lossy().contains(*KORG))
        .filter(|fil| !fil.components().any(|del| del.as_os_str() == "Historik"))
        .filter(|fil| fil.extension().is_some_and(|e| e == "jpg"))
        .map(|fil| fs::read(fil).unwrap())
        .collect();
    i_korgen.sort();
    assert_eq!(i_korgen, [&b"fel innehall!"[..], b"fel versio", b"gammal"]);
    assert_eq!(rapport.meddelanden.len(), 2, "{:?}", rapport.meddelanden);
    assert!(rapport.meddelanden[0].sv.contains("en gång till"));
}

#[test]
fn berattar_vad_som_hander() {
    let p = Prov::ny();
    let stor = vec![7; 3 << 20];
    p.mapp.skriv(r"Källa\2010\ny å.jpg", &stor, AR_2010).skriv(
        r"Mål\2025\bara här.jpg",
        b"malet",
        AR_2025,
    );
    let plan = p.plan(&[
        (r"2025\bara här.jpg", Till::Kallan),
        (r"2010\ny å.jpg", Till::Malet),
    ]);
    allt_klart(&p.kor(plan).unwrap());

    let framsteg = p.framsteg.borrow();
    // Till målet kopieras först, men numren är platserna i planen.
    let handelser: Vec<_> = framsteg
        .iter()
        .filter(|f| !matches!(f, Framsteg::Kopierar { .. } | Framsteg::Verifierar { .. }))
        .collect();
    assert_eq!(
        handelser,
        [
            &Framsteg::Kopierad(1),
            &Framsteg::Kopierad(0),
            &Framsteg::Verifierad(0, None),
            &Framsteg::Verifierad(1, None),
        ]
    );
    let allt = 5 + stor.len() as u64;
    let kopierat = framsteg.iter().rev().find_map(|f| match f {
        Framsteg::Kopierar { byte, .. } => Some(*byte),
        _ => None,
    });
    assert_eq!(kopierat, Some(allt));
    // Verifieringen räknar varje byte en gång och går aldrig bakåt.
    let last: Vec<_> = framsteg
        .iter()
        .filter_map(|f| match f {
            Framsteg::Verifierar { byte, fil } => Some((*byte, *fil)),
            _ => None,
        })
        .collect();
    assert!(last.is_sorted_by_key(|(byte, _)| *byte), "{last:?}");
    assert_eq!(last.last(), Some(&(allt, (1, stor.len() as u64))));
}

#[test]
fn ovanliga_men_vanliga_namn() {
    let p = Prov::ny();
    let djup = format!(
        r"{0}\{0}\{0}\bild.jpg",
        "mapp med långt namn ".repeat(4) + "x"
    );
    let namn = [
        "#rad.jpg",
        ";rad.jpg",
        " mellanslag.jpg",
        "[a] {b} % & ' + !.jpg",
        "-dry-run.jpg",
        "a\u{30a}.jpg",
        "日本.jpg",
        "utan ändelse",
        djup.as_str(),
    ];
    for namn in namn {
        p.mapp
            .skriv(&format!(r"Källa\{namn}"), namn.as_bytes(), AR_2010);
    }
    // Mac visar alltid namnen i samma form, så planen har den formen.
    let visat = |namn| karna::filnamn(OsString::from(namn)).into_string().unwrap();
    let visade = namn.map(visat);
    let plan = p.plan(&visade.each_ref().map(|n| (n.as_str(), Till::Malet)));
    allt_klart(&p.kor(plan).unwrap());
    for namn in namn {
        let kopia = p.las(&format!(r"Mål\{namn}"));
        assert_eq!(kopia.as_deref(), Some(namn.as_bytes()), "{namn}");
    }
}

#[test]
fn farliga_namn_nekas() {
    let p = Prov::ny();
    p.mapp.skriv(r"Källa\a.jpg", b"a", AR_2010);
    for namn in [
        r"..\a.jpg",
        r"m\..\..\a.jpg",
        r".\a.jpg",
        r"C:\a.jpg",
        r"\a.jpg",
        r"\\server\a.jpg",
        // Skiljetecknet i det andra systemet.
        if cfg!(windows) { "m/a.jpg" } else { r"m\a.jpg" },
        "a.jpg:gomd",
        "a.jpg.",
        "a.jpg ",
        "a\nb.jpg",
        "a\u{FF1A}b.jpg",
        "",
    ] {
        let mut plan = p.plan(&[("a.jpg", Till::Malet)]);
        plan.poster[0].sokvag = if namn.contains("m/") || namn == r"m\a.jpg" {
            namn.to_owned()
        } else {
            nativ(namn)
        };
        p.nekas(plan, "tecken som inte kan kopieras");
    }
}

#[test]
fn arkivet_och_fel_mappar_nekas() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"a", AR_2010)
        .skriv(r"Arkiv\2010\b.jpg", b"b", AR_2010);
    let bra = p.plan(&[("a.jpg", Till::Malet)]);
    // Arkivet självt, en mapp i det och en mapp ovanför.
    for sida in ["Arkiv", r"ARKIV\2010", ""] {
        let mut plan = bra.clone();
        plan.mal.sokvag = p.rot(sida).display().to_string();
        p.nekas(plan, "spärrad för kopiering");
        let mut plan = bra.clone();
        plan.kalla.sokvag = p.rot(sida).display().to_string();
        p.nekas(plan, "spärrad för kopiering");
    }
    let mut samma = bra.clone();
    samma.mal = samma.kalla.clone();
    p.nekas(samma, "samma mapp");
    let mut disk = bra.clone();
    disk.mal.volym ^= 1;
    p.nekas(disk, "En annan disk");
    let mut tom = bra.clone();
    tom.poster.clear();
    p.nekas(tom, "Inget är valt");
    // Papperskorgen på en NAS och undanlagda filer rörs aldrig.
    for namn in ["#recycle", "#Recycle", UNDANLAGT, *KORG] {
        p.mapp.skriv(&format!(r"Källa\{namn}\a.jpg"), b"a", AR_2010);
        p.nekas(
            p.plan(&[(&format!(r"{namn}\a.jpg"), Till::Malet)]),
            "kopieras aldrig",
        );
        let mut plan = bra.clone();
        plan.kalla.sokvag = p.rot("Källa").join(namn).display().to_string();
        p.nekas(plan, "används aldrig");
    }
}

/// En länk till arkivet får inte heller användas.
#[test]
fn en_lank_till_arkivet_nekas() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"a", AR_2010)
        .skriv(r"Arkiv\2010\b.jpg", b"b", AR_2010);
    let lank = p.mapp.lank("Genväg", &p.rot("Arkiv"));
    if !p.mapp.rot().join("Genväg").is_symlink() {
        assert!(std::env::var_os("CI").is_none(), "{lank:?}");
        return;
    }
    for sida in ["Genväg", r"Genväg\2010"] {
        let mut plan = p.plan(&[("a.jpg", Till::Malet)]);
        plan.mal.sokvag = p.rot(sida).display().to_string();
        p.nekas(plan, "spärrad för kopiering");
    }
}

/// Appen spärrar inga mappar längre (version 1.0).
#[test]
fn inga_mappar_ar_sparrade() {
    let granser = Granser::inga();
    for sokvag in [
        r"D:\Bilder",
        r"D:\",
        r"\\nas\Bilder\2010",
        r"\\?\UNC\nas\Bilder",
    ] {
        let svar = granser.utanfor_arkivet(Path::new(sokvag));
        assert!(svar.is_ok(), "{sokvag}: {svar:?}");
    }
}

/// Högst upp på en disk eller delning ligger undanlagda filer i mappen.
#[test]
fn undanlagda_filer_kan_ligga_i_malet() {
    use crate::rclone::Jobb;

    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\m\bild.jpg", b"ny", AR_2025)
        .skriv(r"Källa\bild.jpg", b"ny 2", AR_2025)
        .skriv(r"Mål\m\bild.jpg", b"gammal", AR_2010)
        .skriv(r"Mål\bild.jpg", b"gammal 2", AR_2010);
    let filer = ["m/bild.jpg", "bild.jpg"].map(str::to_owned).into();
    let undan = p.rot("Mål").join(*KORG).join("tid");
    let jobb = Jobb {
        fran: p.rot("Källa"),
        till: p.rot("Mål"),
        undan: undan.clone(),
        filer: &filer,
        svarar: &|| true,
    };
    let svar = rclone().kor(&jobb, false, &|_| true).unwrap();
    assert!(svar.fel.is_empty(), "{svar:?}");
    assert_eq!((&svar.kopierade, &svar.undanlagda), (&filer, &filer));
    assert_eq!(p.las(r"Mål\m\bild.jpg").as_deref(), Some(&b"ny"[..]));
    assert_eq!(fs::read(undan.join("m/bild.jpg")).unwrap(), b"gammal");
    assert_eq!(fs::read(undan.join("bild.jpg")).unwrap(), b"gammal 2");
}

/// Provar en sak i taget i den delade mappen.
pub(crate) static DELNINGEN: Mutex<()> = Mutex::new(());

/// `BILDSYNK_DELNING` är en delad mapp på den här datorn, som en NAS.
#[test]
fn natverket_kraver_ett_eget_ja() {
    let Some(delning) = std::env::var_os("BILDSYNK_DELNING").map(PathBuf::from) else {
        assert!(std::env::var_os("CI").is_none(), "BILDSYNK_DELNING saknas");
        return;
    };
    let _ensam = DELNINGEN.lock();
    let p = Prov::ny();
    p.mapp.skriv(r"Källa\m\ny.jpg", b"ny", AR_2010).skriv(
        r"Källa\olika.jpg",
        b"ny version",
        AR_2010,
    );
    let mut plan = p.plan(&[(r"m\ny.jpg", Till::Malet), ("olika.jpg", Till::Malet)]);
    let nas = Diskkalla::ny(&delning).unwrap();
    plan.mal = Rot {
        sokvag: delning.display().to_string(),
        volym: nas.volym(),
    };
    let Ok(Some(Typ::Fil {
        storlek, andrad, ..
    })) = nas.uppgift(Path::new("olika.jpg"))
    else {
        panic!("olika.jpg ska finnas i delningen");
    };
    plan.poster[1].ersatter = Some(Filuppgift {
        storlek,
        andrad: andrad.0,
    });
    let granser = p.granser();
    let kalla = p.rot("Källa");
    assert_eq!(granser.granska(&kalla, &delning), Ok([false, true]));
    let hinder = kontrollera(plan.clone(), &granser, &natverk([true, false])).unwrap_err();
    assert!(hinder[0].orsak.sv.contains("Kryssa i rutan"), "{hinder:?}");

    let rclone = rclone();
    let rapport = kontrollera(plan, &granser, &natverk([false, true]))
        .unwrap()
        .provkor(&rclone)
        .unwrap()
        .kopiera(&rclone, &p.rot("logg"), &|_| true)
        .unwrap();
    allt_klart(&rapport);
    assert_eq!(fs::read(delning.join("m/ny.jpg")).unwrap(), b"ny");
    // Delningen har inget bredvid sig, så den ersatta filen ligger i den.
    let undan = undanlagd(&rapport.filer[1]).unwrap();
    assert!(undan.starts_with(delning.join(*KORG)), "{undan:?}");
    assert_eq!(fs::read(undan).unwrap(), b"gammal");
}

#[test]
fn kopieringen_stoppas_nar_mappen_slutar_svara() {
    use crate::rclone::Jobb;

    let p = Prov::ny();
    p.mapp.skriv(r"Källa\a.jpg", b"a", AR_2010);
    let _last = p.mapp.las_fast(r"Källa\a.jpg");
    let filer = ["a.jpg".to_owned()].into();
    let jobb = Jobb {
        fran: p.rot("Källa"),
        till: p.rot("Mål"),
        undan: p.rot(*KORG),
        filer: &filer,
        svarar: &|| false,
    };
    let svar = rclone().kor(&jobb, false, &|_| true).unwrap();
    assert!(svar.avbruten && !svar.fel.is_empty(), "{svar:?}");
}

#[test]
fn lankar_foljs_aldrig() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\m\a.jpg", b"a", AR_2010)
        .skriv(r"Arkiv\a.jpg", b"arkiv", AR_2010);
    let lank = p.mapp.lank(r"Mål\m", &p.rot("Arkiv"));
    if !p.mapp.rot().join("Mål/m").is_symlink() {
        // Wine har inga länkar. Hos GitHub måste provet göras.
        assert!(std::env::var_os("CI").is_none(), "{lank:?}");
        return;
    }
    let mut plan = p.plan(&[(r"m\a.jpg", Till::Malet)]);
    p.nekas(plan.clone(), "nu en fil där kopian");
    plan.poster[0].ersatter = p.uppgift("Arkiv", "a.jpg");
    p.nekas(plan, "har ändrats sedan");
}

#[test]
fn andringar_sedan_jamforelsen_stoppar_allt() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"a", AR_2010)
        .skriv(r"Källa\b.jpg", b"b", AR_2010)
        .skriv(r"Mål\b.jpg", b"gammal", AR_2010);
    let valda = [("a.jpg", Till::Malet), ("b.jpg", Till::Malet)];
    let plan = p.plan(&valda);

    p.mapp.skriv(r"Källa\a.jpg", b"a", AR_2025);
    p.nekas(plan.clone(), "har ändrats sedan jämförelsen");
    p.mapp.ta_bort(r"Källa\a.jpg");
    p.nekas(plan.clone(), "finns inte längre");
    p.mapp.skriv(r"Källa\a.jpg", b"a", AR_2010);
    p.mapp.skriv(r"Mål\A.JPG", b"x", AR_2010);
    p.nekas(plan.clone(), "nu en fil där kopian");
    p.mapp.ta_bort(r"Mål\A.JPG");
    p.mapp.skriv(r"Mål\b.jpg", b"gammal!", AR_2010);
    p.nekas(plan.clone(), "som ska ersättas har ändrats");
    p.mapp.ta_bort(r"Mål\b.jpg");
    p.nekas(plan.clone(), "som skulle ersättas finns inte");
    p.mapp.skriv(r"Mål\b.jpg", b"gammal", AR_2010);

    let mut dubbel = plan.clone();
    dubbel.poster[1] = dubbel.poster[0].clone();
    dubbel.poster[1].till = Till::Kallan;
    p.nekas(dubbel, "flera gånger");
    allt_klart(&p.kor(plan).unwrap());
}

#[test]
fn andring_efter_provkorningen_stoppar() {
    let p = Prov::ny();
    p.mapp.skriv(r"Källa\a.jpg", b"a", AR_2010);
    let rclone = rclone();
    let fore = p.mapp.avbild();
    let provkord = kontrollera(p.plan(&[("a.jpg", Till::Malet)]), &p.granser(), &villkor())
        .unwrap()
        .provkor(&rclone)
        .unwrap();
    assert!(fore == p.mapp.avbild(), "provkörningen ändrade något");
    assert_eq!(provkord.poster().len(), 1);
    p.mapp.skriv(r"Mål\a.jpg", b"kom emellan", AR_2025);
    let fore = p.mapp.avbild();
    let hinder = provkord
        .kopiera(&rclone, &p.rot("logg"), &|_| true)
        .unwrap_err();
    assert_eq!(hinder[0].sokvag.as_deref(), Some("a.jpg"));
    assert!(fore == p.mapp.avbild());
}

#[test]
fn avbrott_forlorar_inget() {
    let p = Prov::ny();
    let ny = vec![7u8; 300 << 20];
    p.mapp
        .skriv(r"Källa\stor.mov", &ny, AR_2025)
        .skriv(r"Mål\stor.mov", b"gammal", AR_2010)
        .skriv(r"Källa\z.jpg", b"z", AR_2010);
    drop(ny);
    let rapport = p
        .kor_med(
            p.plan(&[("stor.mov", Till::Malet), ("z.jpg", Till::Malet)]),
            &|_| false,
        )
        .unwrap();
    // Hann rclone bli klart före den första lägesrapporten är allt kopierat.
    let stor = &rapport.filer[0];
    let gammal = p
        .las(r"Mål\stor.mov")
        .filter(|d| d == b"gammal")
        .or(undanlagd(stor).and_then(|fil| fs::read(fil).ok()));
    assert_eq!(gammal.as_deref(), Some(&b"gammal"[..]), "{rapport:?}");
    assert_eq!(rapport.lage, Lage::Avbruten);
    // Det som aldrig blev påbörjat är inget fel, och inget läses efter avbrottet.
    assert!(
        (rapport.filer.iter()).all(|fil| fil.utfall.is_none() || fil.overifierad()),
        "{rapport:?}"
    );
    // En halvfärdig kopia ligger inte kvar bland bilderna.
    let kvar: Vec<_> = fs::read_dir(p.rot("Mål")).unwrap().collect();
    assert!(kvar.len() <= 2 && rapport.meddelanden.is_empty());
    assert!(p.las(r"Mål\stor.mov").is_some());
    assert_eq!(p.uppgift("Källa", "stor.mov").unwrap().storlek, 300 << 20);
}

#[test]
fn verifieringen_gar_att_avbryta() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"a", AR_2010)
        .skriv(r"Källa\b.jpg", &vec![1; 5 << 20], AR_2010)
        .skriv(r"Mål\b.jpg", b"gammal", AR_2010)
        .skriv(r"Källa\c.jpg", b"c", AR_2010);
    let filer = ["a.jpg", "b.jpg", "c.jpg"].map(|fil| (fil, Till::Malet));
    let rclone = rclone();
    let rapport = kontrollera(p.plan(&filer), &p.granser(), &villkor())
        .unwrap()
        .provkor(&rclone)
        .unwrap()
        .kopiera(
            &rclone,
            &p.rot("logg"),
            &|steg| !matches!(steg, Framsteg::Verifierar { fil: (1, del), .. } if del > 0),
        )
        .unwrap();
    assert_eq!(rapport.lage, Lage::Avbruten);
    let lagen = |rapport: &Rapport| -> Vec<_> {
        (rapport.filer.iter())
            .map(|fil| (fil.klar(), fil.overifierad()))
            .collect()
    };
    let vantat = [(true, false), (false, true), (false, true)];
    assert_eq!(lagen(&rapport), vantat);
    assert_eq!(
        fs::read(undanlagd(&rapport.filer[1]).unwrap()).unwrap(),
        b"gammal"
    );
    assert_eq!(p.las(r"Mål\c.jpg").unwrap(), b"c");
    let last = rapport::las(&p.rot("logg"), &rapport.tid).unwrap();
    assert_eq!(lagen(&last), vantat);
}

#[test]
fn en_kopia_som_inte_hann_verifieras_gar_att_angra() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"a", AR_2010)
        .skriv(r"Källa\b.jpg", b"ny version", AR_2025)
        .skriv(r"Mål\b.jpg", b"gammal", AR_2010)
        .skriv(r"Källa\c.jpg", b"c", AR_2010);
    let filer = ["a.jpg", "b.jpg", "c.jpg"].map(|fil| (fil, Till::Malet));
    let rclone = rclone();
    let rapport = kontrollera(p.plan(&filer), &p.granser(), &villkor())
        .unwrap()
        .provkor(&rclone)
        .unwrap()
        .kopiera(&rclone, &p.rot("logg"), &|steg| {
            !matches!(steg, Framsteg::Verifierar { .. })
        })
        .unwrap();
    assert!(
        rapport.filer.iter().all(rapport::Fil::overifierad),
        "{rapport:?}"
    );
    // En kopia som har ändrats efteråt är inte längre en kopia av originalet.
    p.mapp.skriv(r"Mål\c.jpg", b"andrad", AR_2025);
    let angring = p.angra(&rapport.tid, &[0, 1, 2]).unwrap();
    let klara: Vec<_> = angring.filer.iter().map(rapport::Fil::klar).collect();
    assert_eq!(klara, [true, true, false], "{angring:?}");
    assert!(p.las(r"Mål\a.jpg").is_none());
    assert_eq!(p.las(r"Mål\b.jpg").unwrap(), b"gammal");
    assert_eq!(p.las(r"Mål\c.jpg").unwrap(), b"andrad");
    assert_eq!(p.las(r"Källa\b.jpg").unwrap(), b"ny version");
}

#[test]
fn en_halvfardig_kopia_raderas_men_inte_en_aldre() {
    let p = Prov::ny();
    let ny = vec![7u8; 300 << 20];
    p.mapp
        .skriv(r"Källa\stor.mov", &ny, AR_2025)
        .skriv(r"Källa\z.jpg", b"z", AR_2010)
        // Från ett tidigare avbrott, före den här versionen.
        .skriv(r"Mål\z.jpg.0a1b2c3d.partial", b"gammal halv", AR_2010);
    drop(ny);
    let rapport = p
        .kor_med(
            p.plan(&[("stor.mov", Till::Malet), ("z.jpg", Till::Malet)]),
            &|byte| byte < 20 << 20,
        )
        .unwrap();
    assert!(rapport.meddelanden.is_empty(), "{rapport:?}");
    let halva: Vec<_> = (p.mapp.avbild().into_keys())
        .filter(|fil| fil.to_string_lossy().ends_with(".partial"))
        .collect();
    // Den äldre ligger i papperskorgen, och ingen annan finns kvar.
    assert_eq!(halva.len(), 1, "{halva:?}");
    assert!(halva[0].to_string_lossy().contains(*KORG), "{halva:?}");
    assert_eq!(fs::read(&halva[0]).unwrap(), b"gammal halv");
}

#[test]
fn last_fil_rapporteras_och_resten_kopieras() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\last.jpg", b"ny", AR_2025)
        .skriv(r"Mål\last.jpg", b"gammal", AR_2010)
        .skriv(r"Källa\oppen.jpg", b"o", AR_2010)
        .skriv(r"Källa\bra.jpg", b"bra", AR_2010);
    let plan = p.plan(&[
        ("last.jpg", Till::Malet),
        ("oppen.jpg", Till::Malet),
        ("bra.jpg", Till::Malet),
    ]);
    let las = [
        p.mapp.las_fast(r"Mål\last.jpg"),
        p.mapp.las_fast(r"Källa\oppen.jpg"),
    ];
    let rapport = p.kor(plan).unwrap();
    drop(las);
    let bra: Vec<bool> = rapport.filer.iter().map(kopierad).collect();
    assert_eq!(bra, [false, false, true], "{rapport:?}");
    assert!(!rapport.meddelanden.is_empty());
    assert_eq!(p.las(r"Mål\last.jpg").as_deref(), Some(&b"gammal"[..]));
}

#[test]
fn full_disk_stoppar_fore_kopieringen() {
    let p = Prov::ny();
    p.mapp.skriv(r"Källa\a.jpg", b"abc", AR_2010);
    let redo = kontrollera(p.plan(&[("a.jpg", Till::Malet)]), &p.granser(), &villkor()).unwrap();
    let marginal = 100 << 20;
    assert!(redo.far_plats(&|_| Ok(marginal + 3)).is_ok());
    let hinder = redo.far_plats(&|_| Ok(marginal + 2)).unwrap_err();
    assert!(hinder[0].orsak.sv.contains("inte plats"), "{hinder:?}");
    let svarar_inte = |_: &Diskkalla| Err(Lasfel::ny("Borta", "Gone"));
    assert!(redo.far_plats(&svarar_inte).is_err());
}

#[test]
fn loggen_far_inte_ligga_i_en_jamford_mapp() {
    let p = Prov::ny();
    p.mapp.skriv(r"Källa\a.jpg", b"a", AR_2010);
    let rclone = rclone();
    let fore = p.mapp.avbild();
    let hinder = kontrollera(p.plan(&[("a.jpg", Till::Malet)]), &p.granser(), &villkor())
        .unwrap()
        .provkor(&rclone)
        .unwrap()
        .kopiera(&rclone, &p.rot(r"Mål\ny\logg"), &|_| true)
        .unwrap_err();
    assert!(hinder[0].orsak.sv.contains("jämförd mapp"), "{hinder:?}");
    assert!(fore == p.mapp.avbild());
}

#[test]
fn fel_rclone_startas_aldrig() {
    let p = Prov::ny();
    assert!(Rclone::i(p.mapp.rot()).is_err());
    for namn in ["rclone.exe", "rclone"] {
        p.mapp.skriv(namn, b"MZ", AR_2010);
    }
    assert!(Rclone::i(p.mapp.rot()).is_err_and(|t| t.sv.contains("inte den version")));
}

#[test]
fn laget_visas_under_kopieringen() {
    let p = Prov::ny();
    p.mapp.skriv(r"Källa\a.jpg", &[1; 5000], AR_2010);
    let mest = Cell::new(0);
    let plan = p.plan(&[("a.jpg", Till::Malet)]);
    let visa = |byte| {
        mest.set(byte);
        true
    };
    allt_klart(&p.kor_med(plan, &visa).unwrap());
    assert_eq!(mest.get(), 5000);
}

/// Hela vägen från jämförelsen till kopiorna.
#[test]
fn planen_fran_jamforelsen_gar_att_kora() {
    use tjanst::korning::{kor, Styrning, Svar, Utfall};
    use tjanst::planering::{tillaten_plan, Val};
    use tjanst::profil::{Mapp, Mappar, Profil};

    let prov = Prov::ny();
    prov.mapp
        .skriv(r"Källa\Öland\ny.jpg", b"ny", AR_2010)
        .skriv(r"Källa\olika.jpg", b"fran kallan", AR_2010)
        .skriv(r"Mål\olika.jpg", b"fran malet", AR_2025)
        .skriv(r"Källa\inte vald.jpg", b"xyz", AR_2010);
    let mapp = |sida: &str| Mapp {
        sokvag: prov.rot(sida).display().to_string(),
        volym: None,
    };
    let profil = Profil {
        namn: "Prov".to_owned(),
        par: vec![Mappar {
            a: mapp("Källa"),
            b: mapp("Mål"),
            urval: Default::default(),
        }],
        ..Profil::ny()
    };
    let app = Testmapp::ny();
    let lager = tjanst::lager::Lager::ny(app.kalla().vanlig_sokvag(Path::new("se.bildsynk.app")));
    let par = kor(&profil, &[], &lager, None, &Styrning::default());
    let svar = Svar { profil, par };
    let Utfall::Klar(resultat) = &svar.par[0].utfall else {
        panic!("{:?}", svar.par[0].utfall);
    };
    let val: Vec<_> = (0..resultat.rader.len())
        .filter(|&i| {
            let fil = resultat.rader[i].a.as_ref().unwrap();
            fil.sokvag != "inte vald.jpg"
        })
        .map(|rad| Val {
            rad,
            till: Till::Malet,
        })
        .collect();
    lager.tillat_kopiering(&svar.profil.par[0], true).unwrap();
    let (plan, _) = tillaten_plan(&svar, &lager, 0, &val).unwrap();

    let rapport = prov.kor(plan).unwrap();
    assert_eq!(rapport.filer.len(), 2);
    allt_klart(&rapport);
    assert_eq!(prov.las(r"Mål\Öland\ny.jpg").unwrap(), b"ny");
    assert_eq!(prov.las(r"Mål\olika.jpg").unwrap(), b"fran kallan");
    assert_eq!(prov.las(r"Källa\olika.jpg").unwrap(), b"fran kallan");
    assert!(prov.las(r"Mål\inte vald.jpg").is_none());
}

#[test]
fn rapporten_stammer() {
    let prov = Prov::ny();
    prov.mapp
        .skriv(r"Källa\Öland\ny.jpg", b"ny", AR_2010)
        .skriv(r"Källa\Öland\olika.jpg", b"fran kallan", AR_2010)
        .skriv(r"Mål\Öland\olika.jpg", b"fran malet", AR_2025)
        .skriv(r"Mål\bara.jpg", b"abc", AR_2010);
    let plan = prov.plan(&[
        (r"Öland\ny.jpg", Till::Malet),
        (r"Öland\olika.jpg", Till::Malet),
        ("bara.jpg", Till::Kallan),
    ]);
    let rapport = prov.kor(plan).unwrap();
    allt_klart(&rapport);
    let undan = undanlagd(&rapport.filer[1]).unwrap();
    assert_eq!(rapport.plats(1, true).unwrap(), undan);
    assert_eq!(fs::read(undan).unwrap(), b"fran malet");
    assert_eq!(rapport.plats(0, true), None);
    assert_eq!(rapport.plats(3, false), None);
    // Kopiorna visas på sidan som de hamnade på.
    // En nätverksmapp på Mac kan skriva å, ä och ö uppdelade i sökvägen.
    let nfc = |plats: PathBuf| karna::filnamn(plats.into_os_string());
    for (nr, plats) in [(0, r"Mål\Öland\ny.jpg"), (2, r"Källa\bara.jpg")] {
        let visad = rapport.plats(nr, false).unwrap();
        assert_eq!(nfc(visad), nfc(prov.rot(plats)));
    }

    // Samma rapport går att läsa senare.
    let mapp = prov.rot("logg");
    assert_eq!(rapport::sparade(&mapp).unwrap(), [&*rapport.tid]);
    let sparad = rapport::las(&mapp, &rapport.tid).unwrap();
    assert_eq!(format!("{sparad:?}"), format!("{rapport:?}"));
}

#[test]
fn en_rapport_som_inte_blev_klar_gar_att_lasa() {
    let prov = Prov::ny();
    prov.mapp
        .skriv(r"Källa\a.jpg", b"a", AR_2010)
        .skriv(r"Källa\b.jpg", b"b", AR_2010);
    let plan = prov.plan(&[("a.jpg", Till::Malet), ("b.jpg", Till::Malet)]);
    let tid = prov.kor(plan).unwrap().tid;
    let mapp = prov.rot("logg");
    let text = prov.las(&format!(r"logg\Rapport {tid}.jsonl")).unwrap();

    // Strömmen gick mitt i raden om den andra filen.
    let rader: Vec<_> = text.split_inclusive(|&byte| byte == b'\n').collect();
    let [start, a, b, forsta, andra, slut] = rader[..] else {
        panic!("{}", String::from_utf8_lossy(&text));
    };
    let halv = [start, a, b, forsta, &andra[..9]].concat();
    prov.mapp
        .skriv(&format!(r"logg\Rapport {tid}.jsonl"), &halv, AR_2025);
    let rapport = rapport::las(&mapp, &tid).unwrap();
    assert_eq!(rapport.lage, Lage::Ofullstandig);
    assert!(kopierad(&rapport.filer[0]) && rapport.filer[1].utfall.is_none());

    // Annat i mappen är ingen rapport, och inget utanför den går att läsa.
    prov.mapp
        .skriv(r"logg\Rapport skrap.jsonl", slut, AR_2025)
        .skriv(r"logg\Kopiering gammal.txt", b"x", AR_2010)
        .skriv("Rapport ute.jsonl", &text, AR_2010);
    assert_eq!(rapport::sparade(&mapp).unwrap(), ["skrap", &tid]);
    for tid in ["skrap", r"..\Rapport ute", "saknas"] {
        assert!(rapport::las(&mapp, tid).is_err(), "{tid}");
    }
    assert!(rapport::sparade(&prov.rot("finns inte"))
        .unwrap()
        .is_empty());
}

#[test]
fn rapporten_visar_aldrig_en_fil_pa_natverket() {
    let rader = r#"{"typ":"start","format":1,"tid":"x","kalla":"\\\\server\\k","mal":"\\\\server\\m"}
{"typ":"fil","sokvag":"a.jpg","till":"malet","storlek":1,"ersatter":false}"#;
    let rader = rader.lines().map(|rad| serde_json::from_str(rad).unwrap());
    let rapport = Rapport::ny(rader).unwrap();
    let fel = rapport.visa_i_utforskaren(0, false).unwrap_err();
    assert!(
        fel.sv.contains(if cfg!(windows) {
            "ligger på nätverket"
        } else {
            // En rapport från Windows, som ligger kvar på en delad mapp.
            "varken på en disk"
        }),
        "{}",
        fel.sv
    );
}
