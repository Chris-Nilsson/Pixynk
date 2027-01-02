//! Prov av papperskorgen och av att ångra. Alla filer är påhittade.

#![allow(clippy::disallowed_methods)]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use karna::filter::{ny_papperskorg, KORGNAMN, UNDANLAGT};

/// Namnet som en ny papperskorg får, efter språket i Windows.
static KORG: std::sync::LazyLock<&str> = std::sync::LazyLock::new(ny_papperskorg);
use karna::kalla::Diskkalla;
use karna::plan::{Plan, Till};
use testdata::{nativ, AR_2010, AR_2025};

use crate::korgfiler::Orsak;
use crate::prov::{allt_klart, natverk, undanlagd, Prov, DELNINGEN};
use crate::rapport::{self, Lage, Slag};
use crate::{angra, flytta, flytta_hit, radera, Framsteg, Hinder, Papperskorg, Rapport, Villkor};

impl Prov {
    /// Som när användaren har valt filer på en sida.
    fn slang(&self, till: Till, filer: &[&str]) -> Result<Rapport, Vec<Hinder>> {
        self.slang_med(self.val(till, filer), &villkor(), &|_| true)
    }

    fn val(&self, till: Till, filer: &[&str]) -> Plan {
        // Planen beskriver filen som kopieras, alltså den på andra sidan.
        let fran = match till {
            Till::Kallan => Till::Malet,
            Till::Malet => Till::Kallan,
        };
        let filer: Vec<_> = filer.iter().map(|fil| (*fil, fran)).collect();
        let mut plan = self.plan(&filer);
        for post in &mut plan.poster {
            post.till = till;
            post.ersatter = None;
        }
        plan
    }

    fn slang_med(
        &self,
        plan: Plan,
        villkor: &Villkor,
        fortsatt: &dyn Fn(Framsteg) -> bool,
    ) -> Result<Rapport, Vec<Hinder>> {
        flytta_hit(
            plan,
            Orsak::Vald,
            &self.granser(),
            villkor,
            &self.rot("logg"),
            fortsatt,
        )
    }

    fn korg(&self) -> Papperskorg {
        self.korg_med(&villkor(), &Default::default())
    }

    fn korg_med(&self, villkor: &Villkor, tidigare: &[Vec<PathBuf>; 2]) -> Papperskorg {
        let sidor = [self.rot("Källa"), self.rot("Mål")];
        Papperskorg::las(
            [&sidor[0], &sidor[1]],
            &self.granser(),
            villkor,
            tidigare,
            &self.rot("logg"),
        )
        .unwrap()
    }

    fn aterstall(&self, korg: &Papperskorg, nr: &[usize]) -> Rapport {
        korg.aterstall(nr, &villkor(), &self.rot("logg"), &|_| true)
            .unwrap()
    }

    fn radera(&self, korg: &Papperskorg, nr: &[usize]) -> Rapport {
        korg.radera(nr, &villkor(), &self.rot("logg"), &|_| true)
            .unwrap()
    }

    pub fn angra(&self, tid: &str, nr: &[usize]) -> Result<Rapport, Vec<Hinder>> {
        let logg = self.rot("logg");
        let rapport = rapport::las(&logg, tid).unwrap();
        angra(&rapport, nr, &self.granser(), &villkor(), &logg, &|_| true)
    }

    /// Alla vanliga filer utom rapporterna och papperskorgens egna.
    pub fn filer(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let rot = self.mapp.rot();
        self.mapp
            .avbild()
            .keys()
            .filter(|fil| fil.is_file())
            .filter_map(|fil| {
                let namn = fil.strip_prefix(rot).ok()?;
                let egen = [r"Historik", "desktop.ini", "Pixynk.ico"]
                    .iter()
                    .any(|egen| {
                        (KORGNAMN.iter()).any(|korg| namn.starts_with(Path::new(korg).join(egen)))
                    });
                (!egen && !namn.starts_with("logg"))
                    .then(|| (namn.to_owned(), fs::read(fil).unwrap()))
            })
            .collect()
    }

    fn historik(&self) -> usize {
        fs::read_dir(self.rot(*KORG).join("Historik")).map_or(0, |filer| filer.count())
    }
}

pub fn villkor() -> Villkor {
    // Provmapparna kan själva ligga på en NAS, när proven körs på en sådan.
    let pa_nas = crate::disk::pa_natverket(&std::env::temp_dir()) == Ok(true);
    Villkor {
        natverk: [pa_nas; 2],
        valda: ["Källa".to_owned(), "Mål".to_owned()],
        ..Villkor::default()
    }
}

pub fn felet(rapport: &Rapport, nr: usize) -> &str {
    &(rapport.filer[nr].utfall.as_ref().unwrap())
        .fel
        .as_ref()
        .unwrap()
        .sv
}

fn flyttad(rapport: &Rapport, nr: usize) -> PathBuf {
    undanlagd(&rapport.filer[nr]).unwrap().to_owned()
}

#[test]
fn en_fil_flyttas_dit_och_tillbaka() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Mål\2010\Öland\a.jpg", b"aa", AR_2010)
        .skriv(r"Mål\2010\kvar.jpg", b"kvar", AR_2010)
        .skriv(r"Källa\2010\Öland\a.jpg", b"kalla", AR_2025);
    let fore = p.filer();
    let uppgift = p.uppgift("Mål", r"2010\Öland\a.jpg");
    let rapport = p.slang(Till::Malet, &[r"2010\Öland\a.jpg"]).unwrap();
    allt_klart(&rapport);
    assert_eq!(rapport.slag, Slag::Papperskorg);
    let plats = flyttad(&rapport, 0);
    assert_eq!(
        plats,
        p.rot(*KORG).join(&rapport.tid).join("2010/Öland/a.jpg")
    );
    assert_eq!(fs::read(&plats).unwrap(), b"aa");
    assert!(p.las(r"Mål\2010\Öland\a.jpg").is_none());
    assert_eq!(p.filer().len(), fore.len());

    let korg = p.korg();
    let [post] = &korg.poster[..] else {
        panic!("{korg:?}");
    };
    assert_eq!((post.till, post.orsak), (Till::Malet, Orsak::Vald));
    assert_eq!(post.sokvag, nativ(r"2010\Öland\a.jpg"));
    assert_eq!(post.flyttad.as_deref(), Some(&*rapport.tid));
    assert_eq!((post.storlek, korg.andra), (2, 0));
    assert!(post.skapad.is_some());

    let rapport = p.aterstall(&korg, &[0]);
    allt_klart(&rapport);
    assert_eq!(rapport.slag, Slag::Aterstallning);
    assert!(p.filer() == fore);
    assert_eq!(p.uppgift("Mål", r"2010\Öland\a.jpg"), uppgift);
    // Papperskorgen är kvar, men tidens mapp och historik är bortstädade.
    assert!(p.korg().poster.is_empty() && p.rot(*KORG).is_dir());
    assert_eq!(p.historik(), 0);
    let kvar = fs::read_dir(p.rot(*KORG)).unwrap().count();
    // Historik, och i Windows även desktop.ini och ikonen.
    assert_eq!(kvar, if cfg!(windows) { 3 } else { 1 });
}

#[test]
fn en_upptagen_plats_skrivs_aldrig_over() {
    let p = Prov::ny();
    p.mapp.skriv(r"Mål\a.jpg", b"gammal", AR_2010);
    p.slang(Till::Malet, &["a.jpg"]).unwrap();
    p.mapp.skriv(r"Mål\A.JPG", b"ny", AR_2025);
    let fore = p.filer();
    let rapport = p.aterstall(&p.korg(), &[0]);
    assert!(felet(&rapport, 0).contains("redan en fil"));
    assert!(p.filer() == fore);

    // Flytten själv skriver inte heller över, även om något hinner emellan.
    let mal = Diskkalla::ny(&p.rot("Mål")).unwrap();
    p.mapp.skriv(r"Mål\b.jpg", b"b", AR_2010);
    let (a, b) = (Path::new("A.JPG"), Path::new("b.jpg"));
    assert!(flytta::fil(&mal, a, &mal, b)
        .unwrap_err()
        .sv
        .contains("redan en fil"));
    assert_eq!(p.las(r"Mål\b.jpg").unwrap(), b"b");
}

/// Två som flyttar till samma plats samtidigt: precis en lyckas, och den andra
/// filen ligger orörd kvar.
#[test]
fn tavlande_flyttar_forlorar_inget() {
    let p = Prov::ny();
    let mal = Diskkalla::ny(&p.rot("Mål")).unwrap();
    for varv in 0..200 {
        let filer = ["a", "b"].map(|namn| format!("{namn}{varv}"));
        for fil in &filer {
            p.mapp.skriv(&format!("Mål/{fil}"), fil.as_bytes(), AR_2010);
        }
        let ny = format!("ny{varv}");
        let start = std::sync::Barrier::new(2);
        let svar = std::thread::scope(|tradar| {
            let flyttar = filer.each_ref().map(|fil| {
                let (mal, ny, start) = (&mal, &ny, &start);
                tradar.spawn(move || {
                    start.wait();
                    flytta::fil(mal, Path::new(fil), mal, Path::new(ny)).is_ok()
                })
            });
            flyttar.map(|flytt| flytt.join().unwrap())
        });
        assert_eq!(
            svar.iter().filter(|&&klar| klar).count(),
            1,
            "{varv}: {svar:?}"
        );
        let (vann, kvar) = if svar[0] { (0, 1) } else { (1, 0) };
        let las = |fil: &str| p.las(&format!("Mål/{fil}"));
        assert_eq!(las(&ny).unwrap(), filer[vann].as_bytes());
        assert_eq!(las(&filer[kvar]).unwrap(), filer[kvar].as_bytes());
        assert_eq!(las(&filer[vann]), None);
    }
}

/// Metoden för diskar där macOS inte själv kan låta bli att skriva över.
#[cfg(not(windows))]
#[test]
fn en_tagen_plats_skrivs_aldrig_over_pa_mac() {
    use crate::flytta_mac::med_tagen_plats;
    let p = Prov::ny();
    p.mapp
        .skriv("Mål/a", b"a", AR_2010)
        .skriv("Mål/b", b"b", AR_2010)
        .skriv("Mål/tom", b"", AR_2010);
    let rot = |namn: &str| p.rot("Mål").join(namn);
    for upptagen in ["b", "tom"] {
        let fel = med_tagen_plats(&rot("a"), &rot(upptagen)).unwrap_err();
        assert_eq!(fel.kind(), std::io::ErrorKind::AlreadyExists);
    }
    assert_eq!(p.las("Mål/a").unwrap(), b"a");
    assert_eq!(p.las("Mål/b").unwrap(), b"b");
    // En mapp går inte att flytta så. Då tas den egna tomma filen bort.
    p.mapp.mapp("Mål/m");
    assert!(med_tagen_plats(&rot("m"), &rot("ny")).is_err());
    assert!(p.las("Mål/ny").is_none() && rot("m").is_dir());
    med_tagen_plats(&rot("a"), &rot("c")).unwrap();
    assert_eq!(
        (p.las("Mål/a"), p.las("Mål/c")),
        (None, Some(b"a".to_vec()))
    );
}

#[test]
fn en_fil_som_inte_gar_att_flytta_stoppar_inte_resten() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\andrad.jpg", b"1", AR_2010)
        .skriv(r"Källa\borta.jpg", b"2", AR_2010)
        .skriv(r"Källa\oppen.jpg", b"3", AR_2010)
        .skriv(r"Källa\bra.jpg", b"4", AR_2010);
    let plan = p.val(
        Till::Kallan,
        &["andrad.jpg", "borta.jpg", "oppen.jpg", "bra.jpg"],
    );
    p.mapp.skriv(r"Källa\andrad.jpg", b"1", AR_2025);
    p.mapp.ta_bort(r"Källa\borta.jpg");
    let last = p.mapp.las_fast(r"Källa\oppen.jpg");
    let rapport = p.slang_med(plan, &villkor(), &|_| true).unwrap();
    drop(last);
    assert!(felet(&rapport, 0).contains("har ändrats"));
    assert!(felet(&rapport, 1).contains("finns inte längre"));
    assert!(
        felet(&rapport, 2).contains(if cfg!(windows) {
            "annat program"
        } else {
            "kunde inte flyttas"
        }),
        "{}",
        felet(&rapport, 2)
    );
    assert!(rapport.filer[3].klar());
    assert_eq!(p.las(r"Källa\andrad.jpg").unwrap(), b"1");
    assert_eq!(p.las(r"Källa\oppen.jpg").unwrap(), b"3");
    assert_eq!(p.korg().poster.len(), 1);
}

#[test]
fn det_gar_att_stoppa_mellan_tva_filer() {
    let p = Prov::ny();
    for fil in ["a", "b", "c"] {
        p.mapp.skriv(&format!(r"Mål\{fil}"), b"x", AR_2010);
    }
    let antal = Cell::new(0);
    let stopp = |_| {
        antal.set(antal.get() + 1);
        antal.get() < 2
    };
    let plan = p.val(Till::Malet, &["a", "b", "c"]);
    let rapport = p.slang_med(plan, &villkor(), &stopp).unwrap();
    assert_eq!(rapport.lage, Lage::Avbruten);
    assert!(rapport.filer[1].klar() && rapport.filer[2].utfall.is_none());
    assert_eq!(p.las(r"Mål\c").unwrap(), b"x");
    assert_eq!(p.korg().poster.len(), 2);
}

#[test]
fn natverk_arkiv_och_farliga_val_nekas() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Mål\a.jpg", b"a", AR_2010)
        .skriv(r"Arkiv\b.jpg", b"b", AR_2010);
    let fore = p.mapp.avbild();
    let nekas = |plan: Plan, villkor: &Villkor, orsak: &str| {
        let hinder = p.slang_med(plan, villkor, &|_| true).unwrap_err();
        assert!(hinder[0].orsak.sv.contains(orsak), "{orsak}: {hinder:?}");
        assert!(fore == p.mapp.avbild(), "{orsak}");
    };
    let bra = p.val(Till::Malet, &["a.jpg"]);
    let mut arkiv = bra.clone();
    arkiv.mal.sokvag = p.rot("Arkiv").display().to_string();
    nekas(arkiv, &villkor(), "spärrad för kopiering");
    let mut disk = bra.clone();
    disk.mal.volym ^= 1;
    nekas(disk, &villkor(), "En annan disk");
    nekas(p.val(Till::Malet, &[]), &villkor(), "Inget är valt");
    // Papperskorgen får inte hamna i arkivet eller i en annan papperskorg.
    p.mapp.mapp(r"annan\Bildsynk papperskorg");
    p.mapp.mapp(r"Arkiv\inre");
    let fore = p.mapp.avbild();
    for (mapp, orsak) in [
        ("Arkiv", "spärrad för kopiering"),
        (r"Arkiv\inre", "spärrad för kopiering"),
        (r"annan\Bildsynk papperskorg", "annan papperskorg"),
        ("finns inte", "kan inte öppnas"),
    ] {
        let villkor = Villkor {
            korg: [None, Some(p.rot(mapp))],
            ..villkor()
        };
        let hinder = p.slang_med(bra.clone(), &villkor, &|_| true).unwrap_err();
        assert!(hinder[0].orsak.sv.contains(orsak), "{hinder:?}");
        assert!(fore == p.mapp.avbild(), "{orsak}");
    }

    // En sökväg som leder ut ur mappen flyttas aldrig.
    p.mapp.skriv("ute.jpg", b"ute", AR_2010);
    for namn in [r"..\ute.jpg", r"\ute.jpg", r"C:\ute.jpg", "a.jpg:x"] {
        let mut plan = bra.clone();
        plan.poster[0].sokvag = namn.to_owned();
        let _ = p.slang_med(plan, &villkor(), &|_| true).map(|rapport| {
            assert!(!rapport.filer[0].klar(), "{namn}");
        });
        assert_eq!(p.las("ute.jpg").unwrap(), b"ute");
        assert_eq!(p.las(r"Mål\a.jpg").unwrap(), b"a");
    }
}

#[test]
fn bara_valda_filer_raderas() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Mål\m\a.jpg", b"aa", AR_2010)
        .skriv(r"Mål\m\b.jpg", b"bb", AR_2010)
        .skriv(r"Mål\kvar.jpg", b"kvar", AR_2010)
        .skriv(r"Källa\m\a.jpg", b"kalla", AR_2010);
    p.slang(Till::Malet, &[r"m\a.jpg", r"m\b.jpg"]).unwrap();
    let korg = p.korg();
    assert_eq!(korg.poster[0].sokvag, nativ(r"m\a.jpg"));
    let mut vantat = p.filer();
    let tid = korg.poster[0].flyttad.clone().unwrap();
    vantat.remove(&Path::new(*KORG).join(&tid).join("m/a.jpg"));
    // Samma nummer två gånger, och ett som inte finns, gör inget mer.
    let rapport = p.radera(&korg, &[0, 0, 99]);
    allt_klart(&rapport);
    assert_eq!((rapport.filer.len(), rapport.slag), (1, Slag::Radering));
    assert!(p.filer() == vantat);
    assert_eq!(p.historik(), 1);

    // Listan är gammal nu, och filen som är kvar har bytts ut.
    assert!(felet(&p.radera(&korg, &[0]), 0).contains("finns inte längre"));
    let b = Path::new(*KORG).join(&tid).join("m/b.jpg");
    p.mapp.skriv(b.to_str().unwrap(), b"bytt!", AR_2025);
    assert!(felet(&p.radera(&korg, &[1]), 0).contains("har ändrats"));
    assert!(felet(&p.aterstall(&korg, &[1]), 0).contains("har ändrats"));

    allt_klart(&p.radera(&p.korg(), &[0]));
    vantat.remove(&b);
    assert!(p.filer() == vantat);
    assert_eq!((p.historik(), p.korg().poster.len()), (0, 0));
    assert!(p.rot(*KORG).is_dir());
}

#[test]
fn inget_utanfor_en_papperskorg_raderas() {
    let p = Prov::ny();
    let b = Path::new(*KORG).join("2010-01-01 00.00.00/b.jpg");
    p.mapp
        .skriv(r"Mål\a.jpg", b"a", AR_2010)
        .skriv(b.to_str().unwrap(), b"b", AR_2010);
    let uppgift = p.uppgift("Mål", "a.jpg").unwrap();
    let mal = Diskkalla::ny(&p.rot("Mål")).unwrap();
    let fel = radera::fil(&mal, Path::new("a.jpg"), &uppgift).unwrap_err();
    assert!(fel.sv.contains("Bara filer i papperskorgen"));
    let korg = Diskkalla::ny(&p.rot(*KORG)).unwrap();
    for sokvag in [r"..\Mål\a.jpg", r"\a.jpg", "", r"C:\a.jpg"] {
        assert!(radera::fil(&korg, Path::new(sokvag), &uppgift).is_err());
    }
    // En mapp är ingen fil, och städningen tar bara tomma mappar.
    let tid = Path::new("2010-01-01 00.00.00");
    assert!(radera::fil(&korg, tid, &uppgift).is_err());
    radera::stada(&korg, &tid.join("x.jpg"));
    radera::stada(&mal, Path::new("m/x.jpg"));
    assert_eq!(p.filer().len(), 2);
}

/// En länk i papperskorgen får inte leda återställning eller radering ut.
#[test]
fn lankar_i_papperskorgen_foljs_aldrig() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Mål\m\a.jpg", b"a", AR_2010)
        .skriv(r"Annat\a.jpg", b"a", AR_2010);
    let rapport = p.slang(Till::Malet, &[r"m\a.jpg"]).unwrap();
    let korg = p.korg();
    let mapp = Path::new(*KORG).join(&rapport.tid).join("m");
    fs::remove_dir_all(p.mapp.rot().join(&mapp)).unwrap();
    let lank = p.mapp.lank(mapp.to_str().unwrap(), &p.rot("Annat"));
    if !p.mapp.rot().join(&mapp).is_symlink() {
        assert!(std::env::var_os("CI").is_none(), "{lank:?}");
        return;
    }
    assert!(!p.radera(&korg, &[0]).filer[0].klar());
    assert!(!p.aterstall(&korg, &[0]).filer[0].klar());
    assert!(p.korg().poster.is_empty());
    assert_eq!(p.las(r"Annat\a.jpg").unwrap(), b"a");
}

#[test]
fn okanda_filer_visas_men_aterstalls_inte() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Mål\a.jpg", b"a", AR_2010)
        .skriv(r"Bildsynk papperskorg\min.jpg", b"egen", AR_2010)
        .skriv(
            r"Bildsynk papperskorg\2010-01-01 00.00.00\m\c.jpg",
            b"utan historik",
            AR_2010,
        );
    p.slang(Till::Malet, &["a.jpg"]).unwrap();
    let korg = p.korg();
    let visas: Vec<_> = (korg.poster.iter())
        .map(|post| (post.sokvag.clone(), post.orsak, post.flyttad.is_some()))
        .collect();
    assert_eq!(
        visas,
        [
            (nativ(r"m\c.jpg"), Orsak::Okand, true),
            (nativ("a.jpg"), Orsak::Vald, true),
            (nativ("min.jpg"), Orsak::Okand, false),
        ]
    );
    let rapport = p.aterstall(&korg, &[0, 1, 2]);
    assert!(felet(&rapport, 0).contains("var filen låg"));
    assert!(rapport.filer[1].klar());
    assert!(felet(&rapport, 2).contains("var filen låg"));
    assert_eq!(p.las(r"Mål\a.jpg").unwrap(), b"a");
    allt_klart(&p.radera(&p.korg(), &[0, 1]));
    assert_eq!(p.filer().len(), 1);
    // En mapp som användaren har gjort själv fick inget märke av appen.
    assert!(!p.rot("Bildsynk papperskorg").join("desktop.ini").exists());
    assert!(!p.rot(*KORG).exists());
}

#[test]
fn tva_sidor_delar_papperskorg_men_blandas_inte() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"kalla", AR_2010)
        .skriv(r"Mål\a.jpg", b"malet", AR_2010)
        .skriv(r"Annan\a.jpg", b"annan", AR_2010);
    p.slang(Till::Kallan, &["a.jpg"]).unwrap();
    p.slang(Till::Malet, &["a.jpg"]).unwrap();
    // En annan jämförelse med samma papperskorg.
    let mut annan = p.val(Till::Malet, &["a.jpg"]);
    annan.mal.sokvag = p.rot("Annan").display().to_string();
    annan.poster[0].fil = p.uppgift("Annan", "a.jpg").unwrap();
    allt_klart(&p.slang_med(annan, &villkor(), &|_| true).unwrap());

    let korg = p.korg();
    let sidor: Vec<_> = korg.poster.iter().map(|post| post.till).collect();
    assert_eq!((sidor, korg.andra), (vec![Till::Kallan, Till::Malet], 1));
    assert_eq!(korg.platser[0], korg.platser[1]);
    allt_klart(&p.aterstall(&korg, &[0, 1]));
    assert_eq!(p.las(r"Källa\a.jpg").unwrap(), b"kalla");
    assert_eq!(p.las(r"Mål\a.jpg").unwrap(), b"malet");
    assert!(p.las(r"Annan\a.jpg").is_none());
}

#[test]
fn en_egen_plats_och_de_tidigare_visas() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Mål\a.jpg", b"a", AR_2010)
        .skriv(r"Mål\b.jpg", b"b", AR_2010)
        .mapp("Egen");
    p.slang(Till::Malet, &["a.jpg"]).unwrap();
    let egen = Villkor {
        korg: [None, Some(p.rot("Egen"))],
        ..villkor()
    };
    let rapport = p
        .slang_med(p.val(Till::Malet, &["b.jpg"]), &egen, &|_| true)
        .unwrap();
    assert!(flyttad(&rapport, 0).starts_with(p.rot("Egen").join(*KORG)));
    assert_eq!(p.korg_med(&egen, &Default::default()).poster.len(), 2);
    // Tillbaka till den vanliga platsen, med den egna som en tidigare.
    let tidigare = [vec![], vec![p.rot("Egen"), p.rot("finns inte")]];
    let korg = p.korg_med(&villkor(), &tidigare);
    assert_eq!((korg.poster.len(), korg.meddelanden.len()), (2, 1));
    allt_klart(&p.aterstall(&korg, &[0, 1]));
}

#[test]
fn ersatta_filer_gar_att_aterstalla() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\m\a.jpg", b"ny", AR_2025)
        .skriv(r"Mål\m\a.jpg", b"gammal", AR_2010);
    let rapport = p.kor(p.plan(&[(r"m\a.jpg", Till::Malet)])).unwrap();
    allt_klart(&rapport);
    let korg = p.korg();
    assert_eq!(korg.poster[0].orsak, Orsak::Ersatt);
    assert_eq!(korg.poster[0].sokvag, nativ(r"m\a.jpg"));
    // Kopian ligger på platsen, så den gamla får inte plats förrän den flyttas.
    assert!(felet(&p.aterstall(&korg, &[0]), 0).contains("Välj Byt tillbaka"));
    p.slang(Till::Malet, &[r"m\a.jpg"]).unwrap();
    let korg = p.korg();
    let nr = |orsak| korg.poster.iter().position(|post| post.orsak == orsak);
    allt_klart(&p.aterstall(&korg, &[nr(Orsak::Ersatt).unwrap()]));
    assert_eq!(p.las(r"Mål\m\a.jpg").unwrap(), b"gammal");
}

#[test]
fn en_ersatt_fil_gar_att_byta_tillbaka() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\m\a.jpg", b"ny", AR_2025)
        .skriv(r"Mål\m\a.jpg", b"gammal", AR_2010)
        .skriv(r"Mål\vald.jpg", b"vald", AR_2010);
    let fore = p.uppgift("Mål", r"m\a.jpg");
    allt_klart(&p.kor(p.plan(&[(r"m\a.jpg", Till::Malet)])).unwrap());
    let kopian = p.uppgift("Mål", r"m\a.jpg");
    p.slang(Till::Malet, &["vald.jpg"]).unwrap();
    let byt = |korg: &Papperskorg, nr: &[usize]| {
        korg.byt_tillbaka(nr, &villkor(), &p.rot("logg"), &|_| true)
    };
    let nr = |korg: &Papperskorg, orsak| korg.poster.iter().position(|post| post.orsak == orsak);

    // Bara den ersatta filen går att byta, och en vald fil stoppar allt.
    let korg = p.korg();
    let ersatt = nr(&korg, Orsak::Ersatt).unwrap();
    let vald = nr(&korg, Orsak::Vald).unwrap();
    assert!(korg.poster[ersatt].kan_bytas && !korg.poster[vald].kan_bytas);
    let allt = p.filer();
    assert!(byt(&korg, &[ersatt, vald]).is_err());
    assert!(byt(&korg, &[]).is_err());

    // Går den gamla inte att flytta ligger den nya kvar på sin plats.
    let gammal = Path::new(*KORG)
        .join(korg.poster[ersatt].flyttad.as_ref().unwrap())
        .join("m/a.jpg");
    let last = p.mapp.las_fast(gammal.to_str().unwrap());
    let rapport = byt(&korg, &[ersatt]).unwrap();
    assert!(felet(&rapport, 0).contains("inget har ändrats"));
    drop(last);
    assert!(p.filer() == allt);

    let rapport = byt(&korg, &[ersatt]).unwrap();
    allt_klart(&rapport);
    assert_eq!(
        (rapport.slag, rapport.filer[0].ersatter),
        (Slag::Aterstallning, true)
    );
    assert_eq!(p.las(r"Mål\m\a.jpg").unwrap(), b"gammal");
    assert_eq!(p.uppgift("Mål", r"m\a.jpg"), fore);
    assert_eq!(fs::read(flyttad(&rapport, 0)).unwrap(), b"ny");
    assert_eq!(p.filer().len(), allt.len(), "inget är borta");

    // Filen som byttes ut går att byta in igen.
    let korg = p.korg();
    let bytt = nr(&korg, Orsak::Bytt).unwrap();
    assert!(korg.poster[bytt].kan_bytas);
    allt_klart(&byt(&korg, &[bytt]).unwrap());
    assert_eq!(p.uppgift("Mål", r"m\a.jpg"), kopian);

    // Är platsen tom är det Återställ som gäller.
    let korg = p.korg();
    let bytt = nr(&korg, Orsak::Bytt).unwrap();
    p.slang(Till::Malet, &[r"m\a.jpg"]).unwrap();
    assert!(felet(&byt(&korg, &[bytt]).unwrap(), 0).contains("Välj Återställ"));
    assert!(!p.korg().poster.iter().any(|post| post.kan_bytas));
    allt_klart(&p.aterstall(&korg, &[bytt]));
    assert_eq!(p.las(r"Mål\m\a.jpg").unwrap(), b"gammal");
}

/// Annars går det inte att se vilken sida som en fil kom från.
#[test]
fn samma_plats_pa_bada_sidor_tar_en_sida_i_taget() {
    let p = Prov::ny();
    p.mapp
        .skriv("Källa\\a.jpg", b"lika", AR_2010)
        .skriv("Mål\\a.jpg", b"lika", AR_2010);
    let fore = p.filer();
    let mut plan = p.val(Till::Kallan, &["a.jpg"]);
    plan.poster.extend(p.val(Till::Malet, &["a.jpg"]).poster);
    let hinder = p.slang_med(plan, &villkor(), &|_| true).unwrap_err();
    assert!(hinder[0].orsak.sv.contains("en sida i taget"));
    assert!(p.filer() == fore);

    for till in [Till::Kallan, Till::Malet] {
        allt_klart(&p.slang(till, &["a.jpg"]).unwrap());
    }
    let korg = p.korg();
    let mut sidor: Vec<_> = korg.poster.iter().map(|post| post.till).collect();
    sidor.sort_by_key(|till| *till == Till::Malet);
    assert_eq!(sidor, [Till::Kallan, Till::Malet]);
    allt_klart(&p.aterstall(&korg, &[0, 1]));
    assert!(p.filer() == fore);
}

#[test]
fn byta_tillbaka_kraver_samma_ja_som_resten() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"ny", AR_2025)
        .skriv(r"Mål\a.jpg", b"gammal", AR_2010);
    allt_klart(&p.kor(p.plan(&[("a.jpg", Till::Malet)])).unwrap());
    let fore = p.filer();
    let mut korg = p.korg();
    // En fil som har ändrats i papperskorgen rörs inte.
    korg.poster[0].storlek += 1;
    let rapport = korg
        .byt_tillbaka(&[0], &villkor(), &p.rot("logg"), &|_| true)
        .unwrap();
    assert!(felet(&rapport, 0).contains("har ändrats"));
    assert!(p.filer() == fore);
}

/// Före version 0.11.0 låg ersatta filer i "Bildsynk undanlagt", utan historik.
#[test]
fn undanlagda_filer_fran_en_aldre_version() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"ny", AR_2025)
        .skriv(r"Mål\a.jpg", b"gammal", AR_2010);
    let tid = p.kor(p.plan(&[("a.jpg", Till::Malet)])).unwrap().tid;
    let (ny, aldre) = (p.rot(*KORG), p.rot(UNDANLAGT));
    fs::create_dir_all(aldre.join(&tid)).unwrap();
    fs::rename(ny.join(&tid).join("a.jpg"), aldre.join(&tid).join("a.jpg")).unwrap();
    fs::remove_dir_all(ny).unwrap();
    let rapportfil = p.rot("logg").join(format!("Rapport {tid}.jsonl"));
    let text = fs::read_to_string(&rapportfil).unwrap();
    let text = text
        .replace(*KORG, UNDANLAGT)
        .replace(r#""format":2"#, r#""format":1"#);
    fs::write(&rapportfil, text).unwrap();
    p.mapp.skriv(
        &format!(r"{UNDANLAGT}\2010-01-01 00.00.00\b.jpg"),
        b"b",
        AR_2010,
    );

    let korg = p.korg();
    let orsaker: Vec<_> = korg.poster.iter().map(|post| post.orsak).collect();
    assert_eq!(orsaker, [Orsak::Okand, Orsak::Ersatt]);
    assert_eq!(korg.poster[1].till, Till::Malet);
    p.mapp.ta_bort(r"Mål\a.jpg");
    let rapport = p.aterstall(&korg, &[1]);
    allt_klart(&rapport);
    assert_eq!(p.las(r"Mål\a.jpg").unwrap(), b"gammal");
    allt_klart(&p.radera(&p.korg(), &[0]));
    assert!(p.rot(UNDANLAGT).is_dir());
}

#[test]
fn en_kopiering_gar_att_angra() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\ny\a.jpg", b"ny", AR_2010)
        .skriv(r"Källa\b.jpg", b"ny version", AR_2025)
        .skriv(r"Mål\b.jpg", b"gammal", AR_2010)
        .skriv(r"Mål\c.jpg", b"malet", AR_2010);
    let fore = p.filer();
    let plan = p.plan(&[
        (r"ny\a.jpg", Till::Malet),
        ("b.jpg", Till::Malet),
        ("c.jpg", Till::Kallan),
    ]);
    let tid = p.kor(plan).unwrap().tid;
    let klar = p.filer();

    let rapport = p.angra(&tid, &[1]).unwrap();
    allt_klart(&rapport);
    assert_eq!(
        (rapport.slag, rapport.av.as_deref()),
        (Slag::Angring, Some(&*tid))
    );
    assert_eq!(p.las(r"Mål\b.jpg").unwrap(), b"gammal");
    assert_eq!(fs::read(flyttad(&rapport, 0)).unwrap(), b"ny version");
    let sparad = rapport::las(&p.rot("logg"), &tid).unwrap();
    assert_eq!(sparad.angrade, [1].into());

    // Resten. Det som redan är ångrat rörs inte igen.
    let rapport = p.angra(&tid, &[0, 1, 2]).unwrap();
    allt_klart(&rapport);
    assert_eq!(rapport.filer.len(), 2);
    let utan_korg = |filer: BTreeMap<PathBuf, Vec<u8>>| {
        let mut filer = filer;
        filer.retain(|fil, _| !fil.starts_with(*KORG));
        filer
    };
    assert!(utan_korg(p.filer()) == fore);
    assert_eq!(klar.len(), p.filer().len(), "inget är borta");
    assert_eq!(p.korg().poster.len(), 3);
    assert!(p.korg().poster.iter().all(|x| x.orsak == Orsak::Angrad));
    let hinder = p.angra(&tid, &[0, 1, 2]).unwrap_err();
    assert!(hinder[0].orsak.sv.contains("inget att ångra"));
    // En ångring går inte att ångra, men filerna går att återställa.
    assert!(p.angra(&rapport.tid, &[0]).is_err());
    let slagen: Vec<_> = (rapport::lista(&p.rot("logg")).unwrap().into_iter())
        .map(|(_, slag)| slag)
        .collect();
    assert_eq!(slagen, [Slag::Angring, Slag::Angring, Slag::Kopiering]);
}

#[test]
fn angra_tar_bara_bort_tomma_mappar_som_kopieringen_skapade() {
    let p = Prov::ny();
    for fil in [r"ny\under\a.jpg", r"ny\b.jpg", r"egen\c.jpg", r"dold\d.jpg"] {
        p.mapp
            .skriv(&format!(r"Källa\{fil}"), fil.as_bytes(), AR_2010);
    }
    // En tom mapp som användaren hade från början.
    fs::create_dir_all(p.rot(r"Mål\egen")).unwrap();
    let filer = [r"ny\under\a.jpg", r"ny\b.jpg", r"egen\c.jpg", r"dold\d.jpg"]
        .map(|fil| (fil, Till::Malet));
    let tid = p.kor(p.plan(&filer)).unwrap().tid;
    p.mapp.skriv(r"Mål\dold\Thumbs.db", b"dold", AR_2010);

    allt_klart(&p.angra(&tid, &[0]).unwrap());
    assert!(!p.rot(r"Mål\ny\under").exists());
    assert!(p.rot(r"Mål\ny\b.jpg").exists());
    allt_klart(&p.angra(&tid, &[1, 2, 3]).unwrap());
    assert!(!p.rot(r"Mål\ny").exists());
    assert!(p.rot(r"Mål\egen").is_dir());
    assert_eq!(p.las(r"Mål\dold\Thumbs.db").unwrap(), b"dold");
    assert!(p.rot(r"Källa\ny\under").is_dir());
}

#[test]
fn macfiler_foljer_med_men_visas_inte() {
    let p = Prov::ny();
    p.mapp.skriv(r"Mål\m\a.jpg", b"a", AR_2010);
    let tid = p.slang(Till::Malet, &[r"m\a.jpg"]).unwrap().tid;
    // Som när NAS:en flyttar den dolda filen, och en som ligger ensam.
    p.mapp
        .skriv(&format!(r"{}\{tid}\m\._a.jpg", *KORG), b"mac", AR_2010)
        .skriv(&format!(r"{}\{tid}\m\._ensam.jpg", *KORG), b"mac", AR_2010);
    let korg = p.korg();
    let visas: Vec<_> = (korg.poster.iter())
        .map(|post| (post.sokvag.clone(), post.orsak))
        .collect();
    assert_eq!(
        visas,
        [
            (nativ(r"m\._ensam.jpg"), Orsak::Okand),
            (nativ(r"m\a.jpg"), Orsak::Vald)
        ]
    );
    assert_eq!(korg.medfoljande, 1);
}

#[test]
fn den_sista_kopian_far_vara_kvar() {
    let p = Prov::ny();
    for fil in ["borta", "andrat", "kopia", "utan gammal", "oppen"] {
        p.mapp
            .skriv(&format!(r"Källa\{fil}"), fil.as_bytes(), AR_2010);
    }
    p.mapp.skriv(r"Mål\utan gammal", b"gammal", AR_2010);
    let filer = ["borta", "andrat", "kopia", "utan gammal", "oppen"].map(|fil| (fil, Till::Malet));
    let rapport = p.kor(p.plan(&filer)).unwrap();
    allt_klart(&rapport);
    p.mapp.ta_bort(r"Källa\borta");
    // Samma storlek och tid, så bara innehållet avslöjar ändringen.
    p.mapp.skriv(r"Källa\andrat", b"ANDRAT", AR_2010);
    p.mapp.skriv(r"Mål\kopia", b"KOPIA", AR_2010);
    fs::remove_file(flyttad(&rapport, 3)).unwrap();
    let last = p.mapp.las_fast(r"Mål\oppen");
    let fore = p.filer_utan(&["oppen"]);
    let angring = p.angra(&rapport.tid, &[0, 1, 2, 3, 4]).unwrap();
    for (nr, orsak) in [
        (0, "Originalet saknas"),
        (1, "Originalet saknas"),
        (2, "Kopian har ändrats"),
        (3, "inte kvar i papperskorgen"),
    ] {
        assert!(felet(&angring, nr).contains(orsak), "{angring:?}");
    }
    assert!(!angring.filer[4].klar());
    assert!(p.filer_utan(&["oppen"]) == fore);
    drop(last);
    assert_eq!(p.las(r"Mål\oppen").unwrap(), b"oppen");
}

impl Prov {
    /// En låst fil går inte att läsa under provet.
    fn filer_utan(&self, namn: &[&str]) -> BTreeMap<PathBuf, u64> {
        let rot = self.mapp.rot();
        let mut kvar = vec![rot.to_owned()];
        let mut filer = BTreeMap::new();
        while let Some(mapp) = kvar.pop() {
            for post in fs::read_dir(mapp).unwrap() {
                let post = post.unwrap();
                let plats = post.path();
                if post.metadata().unwrap().is_dir() {
                    kvar.push(plats);
                } else if !plats.starts_with(rot.join("logg"))
                    && !plats.starts_with(rot.join(*KORG).join("Historik"))
                    && !namn.iter().any(|namn| plats.ends_with(namn))
                {
                    filer.insert(plats, post.metadata().unwrap().len());
                }
            }
        }
        filer
    }
}

/// `BILDSYNK_DELNING` är en delad mapp, och `BILDSYNK_ANNAN_DISK` en mapp på
/// en annan disk än provmapparna.
#[test]
fn papperskorgen_pa_natverket_och_pa_en_annan_disk() {
    let p = Prov::ny();
    p.mapp.skriv(r"Mål\a.jpg", b"a", AR_2010);
    let bra = p.val(Till::Malet, &["a.jpg"]);
    if let Some(annan) = std::env::var_os("BILDSYNK_ANNAN_DISK").map(PathBuf::from) {
        let villkor = Villkor {
            korg: [None, Some(annan.clone())],
            ..villkor()
        };
        let hinder = p.slang_med(bra.clone(), &villkor, &|_| true).unwrap_err();
        assert!(hinder[0].orsak.sv.contains("samma disk"), "{hinder:?}");
        let (mal, annan) = (
            Diskkalla::ny(&p.rot("Mål")).unwrap(),
            Diskkalla::ny(&annan).unwrap(),
        );
        assert_ne!(mal.volym(), annan.volym());
        let a = Path::new("a.jpg");
        assert!(flytta::fil(&mal, a, &annan, a).is_err());
        assert_eq!(annan.uppgift(a), Ok(None));
        assert_eq!(p.las(r"Mål\a.jpg").unwrap(), b"a");
    } else {
        assert!(
            std::env::var_os("CI").is_none(),
            "BILDSYNK_ANNAN_DISK saknas"
        );
    }
    let Some(delning) = std::env::var_os("BILDSYNK_DELNING").map(PathBuf::from) else {
        assert!(std::env::var_os("CI").is_none(), "BILDSYNK_DELNING saknas");
        return;
    };
    let _ensam = DELNINGEN.lock();
    fs::write(delning.join("slang.jpg"), b"nas").unwrap();
    // En nätverksmapp visar först datorns egen tid för en nyskriven fil, och
    // efter flytten serverns. Riktiga bilder har en satt tid, som rclone sätter.
    let tid = std::time::UNIX_EPOCH + std::time::Duration::from_secs(AR_2010);
    let fil = fs::File::options()
        .write(true)
        .open(delning.join("slang.jpg"))
        .unwrap();
    fil.set_modified(tid).unwrap();
    drop(fil);
    let nas = Diskkalla::ny(&delning).unwrap();
    let mut plan = bra;
    plan.mal.sokvag = delning.display().to_string();
    plan.mal.volym = nas.volym();
    plan.poster[0].sokvag = "slang.jpg".to_owned();
    let Ok(Some(karna::kalla::Typ::Fil {
        storlek, andrad, ..
    })) = nas.uppgift(Path::new("slang.jpg"))
    else {
        panic!("filen ska finnas i delningen");
    };
    plan.poster[0].fil.storlek = storlek;
    plan.poster[0].fil.andrad = andrad.0;
    let nej = natverk([true, false]);
    let hinder = p.slang_med(plan.clone(), &nej, &|_| true).unwrap_err();
    assert!(hinder[0].orsak.sv.contains("Kryssa i rutan"), "{hinder:?}");

    let ja = natverk([false, true]);
    allt_klart(&p.slang_med(plan, &ja, &|_| true).unwrap());
    let las = || {
        let sidor = [p.rot("Källa"), delning.clone()];
        Papperskorg::las(
            [&sidor[0], &sidor[1]],
            &p.granser(),
            &ja,
            &Default::default(),
            &p.rot("logg"),
        )
        .unwrap()
    };
    let korg = las();
    let hitta = |post: &crate::Korgpost| post.sokvag == "slang.jpg";
    let nr = [korg.poster.iter().position(hitta).unwrap()];
    let logg = p.rot("logg");
    assert!(korg.aterstall(&nr, &nej, &logg, &|_| true).is_err());
    assert!(korg.radera(&nr, &nej, &logg, &|_| true).is_err());
    allt_klart(&korg.aterstall(&nr, &ja, &logg, &|_| true).unwrap());
    assert_eq!(fs::read(delning.join("slang.jpg")).unwrap(), b"nas");
    fs::remove_file(delning.join("slang.jpg")).unwrap();
}

/// Visar vad en nätverksmapp på Mac svarar i varje steg. Körs bara av
/// `verktyg/mac/nasprov/kor.sh`, mot en provmapp som användaren har valt.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "körs bara av verktyg/mac/nasprov/kor.sh"]
fn nas_diagnos() {
    use std::process::Command;
    use std::time::Duration;
    let fel = |e: std::io::Error| e.raw_os_error();
    let rclone = Path::new(&std::env::var_os("BILDSYNK_RCLONE").unwrap()).join("rclone");
    // Läget som mätningen 2027-01-02 15.01 visade: efter en fil med å i
    // Källa hittas Källa inte längre med sitt namn i NFC.
    for nr in 0..3 {
        let mapp = testdata::Testmapp::ny();
        println!("--- omgång {nr}");
        mapp.mapp("Källa");
        mapp.mapp("Mål");
        mapp.skriv(r"Källa\2010\ny å.jpg", b"ny", AR_2010);
        mapp.skriv(r"Källa\Öland\a.jpg", b"a", AR_2010);
        std::thread::sleep(Duration::from_secs(2));
        let nfc = mapp.rot().join("Källa");
        let nfd = mapp.rot().join("Ka\u{308}lla");
        let koll = |steg: &str| {
            println!(
                "  {steg}: Källa NFC {:?}, NFD {:?}; Öland NFC {:?}, NFD {:?}",
                nfc.symlink_metadata().map(|_| ()).map_err(fel),
                nfd.symlink_metadata().map(|_| ()).map_err(fel),
                nfc.join("Öland")
                    .symlink_metadata()
                    .map(|_| ())
                    .map_err(fel),
                nfd.join("O\u{308}land")
                    .symlink_metadata()
                    .map(|_| ())
                    .map_err(fel),
            );
        };
        koll("efter 2 s");
        // rclone på tre sätt, var och en till en egen mapp i Mål.
        let satt: [(&str, &Path, &str, bool); 3] = [
            (
                "NFC, med normalisering",
                &nfc,
                "2010/ny å.jpg\nÖland/a.jpg\n",
                true,
            ),
            (
                "NFC, utan normalisering",
                &nfc,
                "2010/ny å.jpg\nÖland/a.jpg\n",
                false,
            ),
            (
                "NFD, utan normalisering",
                &nfd,
                "2010/ny a\u{30a}.jpg\nO\u{308}land/a.jpg\n",
                false,
            ),
        ];
        for (k, (namn, fran, lista, norm)) in satt.into_iter().enumerate() {
            let till = mapp.rot().join(format!("Mål/{k}"));
            let mut kommando = Command::new(&rclone);
            kommando
                .arg("copy")
                .arg(fran)
                .arg(&till)
                .args(["--files-from-raw", "-", "--config=", "--local-no-clone"])
                .args(["--retries=1", "--log-level=ERROR"])
                .env_clear()
                .stdin(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            if norm {
                kommando.arg("--local-unicode-normalization");
            }
            let mut barn = kommando.spawn().unwrap();
            use std::io::Write;
            barn.stdin
                .take()
                .unwrap()
                .write_all(lista.as_bytes())
                .unwrap();
            let svar = barn.wait_with_output().unwrap();
            let fel_text = String::from_utf8_lossy(&svar.stderr);
            let mut filer: Vec<String> = Vec::new();
            for del in ["2010", "Öland"] {
                if let Ok(l) = fs::read_dir(till.join(del)) {
                    filer.extend(l.map(|p| format!("{del}/{:?}", p.unwrap().file_name())));
                }
            }
            println!(
                "  rclone {namn}: kod {:?}, kopierat {filer:?}, fel {:?}",
                svar.status.code(),
                fel_text.lines().take(3).collect::<Vec<_>>()
            );
        }
        koll("efter rclone");
    }
}
