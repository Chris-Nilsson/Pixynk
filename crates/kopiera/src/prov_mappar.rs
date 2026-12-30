//! Prov av mappar utan filer, och av filer som är raderade på den andra sidan.

#![allow(clippy::disallowed_methods)]

use std::fs;

use karna::plan::{Filuppgift, Plan, Planpost, Till};
use testdata::{AR_2010, AR_2025};

use crate::prov::{allt_klart, Prov};
use crate::prov_papperskorg::{felet, villkor};
use crate::{flytta_hit, ta_bort_tomma, Orsak};

impl Prov {
    fn finns(&self, mapp: &str) -> bool {
        self.mapp.rot().join(mapp).is_dir()
    }

    fn med_mappar(&self, filer: &[(&str, Till)], mappar: &[(&str, Till)]) -> Plan {
        let mut plan = self.plan(filer);
        plan.poster
            .extend(mappar.iter().map(|&(mapp, till)| Planpost {
                sokvag: mapp.to_owned(),
                till,
                fil: Filuppgift::default(),
                ersatter: None,
                mapp: true,
            }));
        plan
    }
}

#[test]
fn tomma_mappar_skapas_och_kan_angras() {
    let p = Prov::ny();
    p.mapp.mapp(r"Källa\Familj\Höst");
    p.mapp.mapp(r"Mål\Sommar");
    p.mapp.skriv(r"Källa\Resa\a.jpg", b"a", AR_2010);
    let mappar = [(r"Familj\Höst", Till::Malet), ("Sommar", Till::Kallan)];
    let rapport = p
        .kor(p.med_mappar(&[(r"Resa\a.jpg", Till::Malet)], &mappar))
        .unwrap();
    allt_klart(&rapport);
    let slag: Vec<_> = rapport.filer.iter().map(|fil| fil.mapp).collect();
    assert_eq!(slag, [false, true, true]);
    assert!(p.finns(r"Mål\Familj\Höst") && p.finns(r"Källa\Sommar"));

    // Bara en mapp som fortfarande är tom tas bort igen.
    p.mapp.skriv(r"Källa\Sommar\ny.jpg", b"ny", AR_2010);
    let svar = p.angra(&rapport.tid, &[0, 1, 2]).unwrap();
    assert!(svar.filer[..2].iter().all(|fil| fil.klar()));
    assert!(felet(&svar, 2).contains("inte tom"));
    assert!(!p.finns(r"Mål\Familj") && !p.finns(r"Mål\Resa"));
    assert!(p.finns(r"Källa\Sommar") && p.finns(r"Källa\Familj\Höst"));
}

#[test]
fn bara_mappar_gar_att_kopiera_utan_filer() {
    let p = Prov::ny();
    p.mapp.mapp(r"Källa\Höst");
    let plan = || p.med_mappar(&[], &[("Höst", Till::Malet)]);
    allt_klart(&p.kor(plan()).unwrap());
    // Finns den redan är det inget fel, men då är det inte vår att ta bort.
    let igen = p.kor(plan()).unwrap();
    allt_klart(&igen);
    let svar = p.angra(&igen.tid, &[0]).unwrap();
    assert!(felet(&svar, 0).contains("får vara kvar") && p.finns(r"Mål\Höst"));

    p.nekas(p.med_mappar(&[], &[("Borta", Till::Malet)]), "finns inte");
    p.mapp.mapp(r"Källa\Vinter");
    p.mapp.skriv(r"Mål\Vinter", b"en fil", AR_2010);
    p.nekas(p.med_mappar(&[], &[("Vinter", Till::Malet)]), "en fil");
}

#[test]
fn bara_tomma_mappar_som_saknas_pa_andra_sidan_tas_bort() {
    let p = Prov::ny();
    p.mapp.mapp(r"Källa\Bort\Inre");
    p.mapp.mapp(r"Källa\Finns");
    p.mapp.mapp(r"Mål\Finns");
    p.mapp.skriv(r"Källa\Dold\._a.jpg", b"x", AR_2010);
    let plan = p.plan(&[]);
    let tomma = ["Bort", r"Bort\Inre", "Finns", "Dold", r"..\Mål\Finns"]
        .map(|mapp| (Till::Kallan, mapp.to_owned()));
    let rotter = [&plan.kalla, &plan.mal];
    let borta = ta_bort_tomma(rotter, &tomma, &p.granser(), &villkor()).unwrap();
    let borta: Vec<_> = borta.iter().map(|(_, mapp)| mapp.as_str()).collect();
    assert_eq!(borta, [r"Bort\Inre", "Bort"]);
    assert!(!p.finns(r"Källa\Bort"));
    for kvar in [r"Källa\Finns", r"Mål\Finns", r"Källa\Dold"] {
        assert!(p.finns(kvar), "{kvar}");
    }
}

#[test]
fn en_raderad_fil_foljer_bara_med_om_den_fortfarande_ar_borta() {
    let p = Prov::ny();
    p.mapp
        .skriv(r"Källa\a.jpg", b"aa", AR_2010)
        .skriv(r"Källa\b.jpg", b"bb", AR_2010)
        .skriv(r"Källa\c.jpg", b"cc", AR_2010);
    let mut plan = p.plan(&["a.jpg", "b.jpg", "c.jpg"].map(|fil| (fil, Till::Malet)));
    for post in &mut plan.poster {
        post.till = Till::Kallan;
    }
    // Efter jämförelsen kom den ena tillbaka och den andra ändrades.
    p.mapp
        .skriv(r"Mål\b.jpg", b"bb", AR_2010)
        .skriv(r"Källa\c.jpg", b"ny", AR_2025);
    let rapport = flytta_hit(
        plan,
        Orsak::Raderad,
        &p.granser(),
        &villkor(),
        &p.rot("logg"),
        &|_| true,
    )
    .unwrap();
    assert!(rapport.filer[0].klar());
    assert!(felet(&rapport, 1).contains("ändrats") && felet(&rapport, 2).contains("ändrats"));
    let ligger = rapport.filer[0].utfall.as_ref().unwrap();
    let ligger = ligger.undanlagd.as_ref().unwrap();
    assert_eq!(fs::read(ligger).unwrap(), b"aa");
    let kvar: Vec<_> = ["a", "b", "c"]
        .map(|n| p.las(&format!(r"Källa\{n}.jpg")))
        .into();
    assert_eq!(kvar, [None, Some(b"bb".to_vec()), Some(b"ny".to_vec())]);
}
