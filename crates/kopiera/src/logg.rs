//! Sparar rapporten medan kopieringen pågår. Skriver bara nya filer i
//! programmets egen mapp, aldrig i en mapp som jämförs och aldrig över en
//! gammal rapport.

#![allow(clippy::disallowed_methods)]

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use karna::kalla::Diskkalla;

use crate::rapport::{filnamn, Rad};

pub(crate) struct Logg {
    fil: File,
    /// Allt som har skrivits. Finns även om disken har blivit full.
    pub rader: Vec<Rad>,
}

impl Logg {
    pub fn ny(mapp: &Path, tid: &str, jamforda: [&Diskkalla; 2]) -> io::Result<Self> {
        // Närmaste mapp som finns avgör, så att inget skapas på fel ställe.
        let finns = mapp.ancestors().find(|m| m.is_dir()).unwrap_or(mapp);
        let finns = Diskkalla::ny(finns).map_err(|e| io::Error::other(e.0.sv))?;
        if jamforda.iter().any(|sida| sida.innehaller(&finns)) {
            return Err(io::Error::other(
                "rapporten får inte ligga i en jämförd mapp",
            ));
        }
        fs::create_dir_all(mapp)?;
        Ok(Self {
            fil: File::create_new(mapp.join(filnamn(tid)))?,
            rader: Vec::new(),
        })
    }

    /// Raderna finns på disken när anropet är klart, även om strömmen går.
    pub fn skriv(&mut self, rader: Vec<Rad>) -> io::Result<()> {
        let mut text = Vec::new();
        for rad in &rader {
            serde_json::to_writer(&mut text, rad)?;
            text.push(b'\n');
        }
        self.rader.extend(rader);
        self.fil.write_all(&text)?;
        karna::till_disken(&self.fil)
    }
}
