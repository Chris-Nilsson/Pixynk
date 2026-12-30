//! Etapp 5: arkivet är stort. Listorna får inte ta orimlig tid på sig.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use karna::compare::{jamfor, Villkor};
use karna::filter::Filter;
use karna::kalla::{Kalla, Lasfel, Post, Tid, Typ};
use karna::urval::Urval;

/// En påhittad disk med många filer. Filens innehåll är dess storlek.
#[derive(Default)]
struct Stor {
    mappar: BTreeMap<PathBuf, BTreeMap<OsString, Typ>>,
}

impl Stor {
    fn mapp(&mut self, mapp: &str) {
        let mut under = PathBuf::from(mapp);
        self.mappar.entry(under.clone()).or_default();
        while let (Some(namn), Some(ovanfor)) = (under.file_name(), under.parent()) {
            let (namn, ovanfor) = (namn.to_owned(), ovanfor.to_owned());
            let mapp = self.mappar.entry(ovanfor.clone()).or_default();
            if mapp.insert(namn, Typ::Mapp).is_some() {
                break;
            }
            under = ovanfor;
        }
    }

    fn fil(&mut self, mapp: &str, namn: &str, storlek: u64, sekund: u64) {
        self.mapp(mapp);
        let typ = Typ::Fil {
            storlek,
            andrad: Tid(sekund * Tid::SEKUND),
            bara_i_molnet: false,
        };
        self.mappar
            .entry(mapp.into())
            .or_default()
            .insert(namn.into(), typ);
    }
}

impl Kalla for Stor {
    fn kontrollera_rot(&self) -> Result<(), Lasfel> {
        Ok(())
    }

    fn lista(&self, mapp: &Path) -> Result<Vec<Post>, Lasfel> {
        let poster = self.mappar.get(mapp).into_iter().flatten();
        Ok(poster
            .map(|(namn, typ)| Post {
                namn: namn.clone(),
                typ: typ.clone(),
            })
            .collect())
    }

    fn oppna(&self, fil: &Path) -> Result<Box<dyn Read + '_>, Lasfel> {
        // Kopiorna har samma siffror sist i namnet men olika mappar och namn.
        let namn = fil.file_stem().unwrap_or_default().to_string_lossy();
        let siffror: String = namn.chars().filter(char::is_ascii_digit).collect();
        Ok(Box::new(Cursor::new(siffror.into_bytes())))
    }
}

#[test]
fn trehundratusen_filer_jamfors_snabbt() {
    let (mut a, mut b) = (Stor::default(), Stor::default());
    for i in 0..200_000u64 {
        let mapp = format!("{}\\{:04}", 1990 + i / 6000, i / 50);
        let namn = format!("DSC{i:06}.JPG");
        a.fil(&mapp, &namn, 1000 + i, i);
        // Var hundrade fil har en annan tid i målet.
        b.fil(
            &mapp,
            &namn,
            1000 + i,
            if i % 100 == 0 { i + 9999 } else { i },
        );
    }
    for i in 0..50_000u64 {
        // Hela mappar som heter olika.
        let namn = format!("IMG{i:06}.JPG");
        a.fil(&format!("Gammal {}", i / 25), &namn, 5000 + i, i);
        b.fil(&format!("Ny {}", i / 25), &namn, 5000 + i, i);
    }
    for i in 0..20_000u64 {
        // Alla är lika stora och lika gamla, men heter olika.
        a.fil("Export", &format!("a{i}.xmp"), 777, 5);
        b.fil("Export", &format!("b{i}.xmp"), 777, 5);
        a.fil("Bara här", &format!("{i}.tif"), 9_000_000 + i, i);
    }
    for i in 0..5000u64 {
        a.mapp(&format!("Tomma {}\\{i}", i / 100));
    }
    let start = Instant::now();
    let villkor = Villkor {
        filter: &Filter::default(),
        urval: &Urval::default(),
        radata: None,
        nu: Tid(u64::MAX),
        olika_diskar: true,
        minne: None,
        misstankt: None,
    };
    let r = jamfor(&a, &b, &villkor, &|_| true).unwrap();
    let tid = start.elapsed();
    println!("{tid:?}");
    assert_eq!(r.ser_likadana_ut.len(), 198_000);
    assert_eq!(r.skillnader.len(), 2000);
    assert_eq!((r.bara_pa_a.len(), r.bara_pa_b.len()), (90_000, 70_000));
    assert_eq!((r.tomma_pa_a.len(), r.tomma_pa_b.len()), (5000, 0));
    assert!(tid < Duration::from_secs(60), "tog {tid:?}");
}
