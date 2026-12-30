//! Lägger in schemat i Windows Schemaläggaren, så att det körs även när
//! Pixynk är stängt. Enda filen i fönstrets paket som får starta något, och
//! bara `schtasks.exe` med de fasta argumenten här. `verktyg/
//! kontrollera_skrivskydd.py` vaktar det.
//!
//! Uppgiften är användarens egen. Den kräver ingen administratör, inget
//! lösenord, och den väcker aldrig datorn.

#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::fmt::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use karna::skriv;
use karna::text::Text;
use tjanst::lager::Lager;

/// Säger åt programmet att köra schemat och sedan avsluta.
pub const ARGUMENT: &str = "--schema";

/// Windows tillåter högst så många tider i en uppgift.
const HOGST: usize = 48;
/// Så många uppgifter räcker till varje klockslag som går att välja, var femte
/// minut ett helt dygn.
const UPPGIFTER: usize = 24 * 12 / HOGST;

/// Ett klockslag, och vilka dagar det gäller.
type Tid = ((u8, u8), [bool; 7]);

const UTAN_FONSTER: u32 = 0x0800_0000;

const DAGAR: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

fn schtasks(argument: &[&str]) -> std::io::Result<Output> {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Command::new(PathBuf::from(windows).join(r"System32\schtasks.exe"))
        .args(argument)
        .creation_flags(UTAN_FONSTER)
        .output()
}

/// Uppgifterna heter olika för olika användare av samma dator.
fn namn(nr: usize) -> String {
    uppgiftsnamn("Pixynk", nr)
}

/// Namnet uppgifterna hade före version 1.0, när appen hette Bildsynk.
fn gammalt_namn(nr: usize) -> String {
    uppgiftsnamn("Bildsynk", nr)
}

fn uppgiftsnamn(app: &str, nr: usize) -> String {
    let anvandare = std::env::var("USERNAME").unwrap_or_default();
    let anvandare: String = (anvandare.chars())
        .filter(|tecken| tecken.is_alphanumeric())
        .collect();
    if nr == 0 {
        format!("{app} {anvandare}")
    } else {
        format!("{app} {anvandare} {}", nr + 1)
    }
}

fn finns(namn: &str) -> bool {
    schtasks(&["/Query", "/TN", namn]).is_ok_and(|svar| svar.status.success())
}

/// Tar bort uppgifter med det gamla namnet. Svarar om någon fanns, och då
/// läggs tiderna in igen med det nya namnet.
fn ta_bort_gamla() -> Result<bool, Text> {
    let mut fanns = false;
    for nr in 0..UPPGIFTER {
        let gammal = gammalt_namn(nr);
        if finns(&gammal) {
            utfor(&["/Delete", "/TN", &gammal, "/F"])?;
            fanns = true;
        }
    }
    Ok(fanns)
}

/// Det som lades in senast, i appens egen mapp.
fn inlagd(nr: usize) -> String {
    if nr == 0 {
        "schemauppgift.xml".to_owned()
    } else {
        format!("schemauppgift-{}.xml", nr + 1)
    }
}

/// Tiderna för alla scheman som ska köras även när Pixynk är stängt, delade
/// på så många uppgifter som behövs. En uppgift kör allt som är dags, så
/// scheman med samma klockslag delar på en tid.
fn tider(lager: &Lager) -> Result<Vec<Vec<Tid>>, Text> {
    let mut alla: BTreeMap<(u8, u8), [bool; 7]> = BTreeMap::new();
    for schema in lager.profiler()?.into_iter().flat_map(|p| p.scheman) {
        if schema.pa && schema.aven_stangt {
            let dagar = alla.entry((schema.timme, schema.minut)).or_default();
            for (dag, vald) in dagar.iter_mut().zip(schema.dagar) {
                *dag |= vald;
            }
        }
    }
    let alla: Vec<Tid> = alla.into_iter().collect();
    Ok(alla.chunks(HOGST).map(<[Tid]>::to_vec).collect())
}

/// Om något schema inte finns i Windows. Användaren kan själv ha tagit bort
/// uppgiften.
pub fn saknas(lager: &Lager) -> bool {
    let antal = tider(lager).map_or(0, |tider| tider.len());
    (0..antal).any(|nr| !finns(&namn(nr)))
}

/// Lägger in tiderna i Windows, och tar bort de uppgifter som inte behövs
/// längre. Utan `tvinga` görs inget om det redan är rätt.
pub fn uppdatera(lager: &Lager, tvinga: bool) -> Result<(), Text> {
    let program = std::env::current_exe().map_err(|e| Text::lika(&e.to_string()))?;
    let tider = tider(lager)?;
    let tvinga = ta_bort_gamla()? || tvinga;
    for nr in 0..UPPGIFTER {
        let fil = inlagd(nr);
        let fore = lager.text(&fil)?;
        match tider.get(nr) {
            Some(tider) => {
                let ny = xml(&program, tider);
                if ny != fore || tvinga {
                    lagg_in(lager, nr, &ny)?;
                }
            }
            None if fore.is_empty() => {}
            None => {
                if finns(&namn(nr)) {
                    utfor(&["/Delete", "/TN", &namn(nr), "/F"])?;
                }
                lager.skriv_text(&fil, "")?;
            }
        }
    }
    Ok(())
}

fn lagg_in(lager: &Lager, nr: usize, xml: &str) -> Result<(), Text> {
    let fil = inlagd(nr);
    lager.skriv_text(&fil, xml)?;
    let plats = lager.plats(&fil).display().to_string();
    let svar = utfor(&["/Create", "/TN", &namn(nr), "/XML", &plats, "/F"]);
    if svar.is_err() {
        // Ett nytt försök görs nästa gång.
        lager.skriv_text(&fil, "-")?;
    }
    svar
}

fn utfor(argument: &[&str]) -> Result<(), Text> {
    let fel = |orsak: &str| {
        Text::av(|s| {
            skriv!(
                s,
                "Windows Schemaläggaren kunde inte ändras: {}",
                "The Windows Task Scheduler could not be changed: {}",
                orsak.trim()
            )
        })
    };
    let svar = schtasks(argument).map_err(|e| fel(&e.to_string()))?;
    if svar.status.success() {
        return Ok(());
    }
    Err(fel(&String::from_utf8_lossy(&svar.stderr)))
}

/// Allt utanför vanliga bokstäver skrivs som nummer, så att filens kodning
/// inte spelar någon roll.
fn skydda(text: &str) -> String {
    let mut ut = String::new();
    for tecken in text.chars() {
        if tecken.is_ascii() && !"&<>\"'".contains(tecken) {
            ut.push(tecken);
        } else {
            let _ = write!(ut, "&#{};", u32::from(tecken));
        }
    }
    ut
}

fn xml(program: &Path, klockslag: &[Tid]) -> String {
    let mut tider = String::new();
    for ((timme, minut), valda) in klockslag {
        let dagar: String = (DAGAR.iter().zip(valda))
            .filter(|(_, vald)| **vald)
            .map(|(dag, _)| format!("<{dag} />"))
            .collect();
        let _ = write!(
            tider,
            r"
    <CalendarTrigger>
      <StartBoundary>2026-01-01T{timme:02}:{minut:02}:00</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByWeek><DaysOfWeek>{dagar}</DaysOfWeek><WeeksInterval>1</WeeksInterval></ScheduleByWeek>
    </CalendarTrigger>"
        );
    }
    let mapp = program.parent().unwrap_or(Path::new(""));
    format!(
        r#"<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Pixynk</Description>
  </RegistrationInfo>
  <Triggers>{tider}
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{}</Command>
      <Arguments>{ARGUMENT}</Arguments>
      <WorkingDirectory>{}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#,
        skydda(&program.display().to_string()),
        skydda(&mapp.display().to_string()),
    )
}

#[cfg(test)]
mod tests {
    use testdata::Testmapp;
    use tjanst::profil::{Mapp, Mappar, Profil};
    use tjanst::schema::{self, Riktning, Schema};

    use super::*;

    #[test]
    fn uppgiften_beskriver_tiderna_och_programmet() {
        let tid = ((6, 5), [true, false, false, false, false, false, true]);
        let xml = xml(Path::new(r"C:\Åsa & Co\Pixynk.exe"), &[tid]);
        assert!(xml.is_ascii());
        for del in [
            "T06:05:00",
            "<DaysOfWeek><Monday /><Sunday /></DaysOfWeek>",
            r"<Command>C:\&#197;sa &#38; Co\Pixynk.exe</Command>",
            r"<WorkingDirectory>C:\&#197;sa &#38; Co</WorkingDirectory>",
            "<WakeToRun>false</WakeToRun>",
            "<RunLevel>LeastPrivilege</RunLevel>",
        ] {
            assert!(xml.contains(del), "{del}");
        }
    }

    #[test]
    fn manga_scheman_delas_pa_flera_uppgifter() {
        let mapp = Testmapp::ny();
        let lager = Lager::ny(mapp.rot().join("App"));
        let sida = |namn: &str| Mapp {
            sokvag: mapp.mapp(namn).display().to_string(),
            volym: None,
        };
        let par = Mappar {
            a: sida("Källa"),
            b: sida("Mål"),
            urval: BTreeMap::new(),
        };
        let profil = Profil {
            namn: "Prov".to_owned(),
            par: vec![par],
            ..Profil::ny()
        };
        lager.spara(profil, None).unwrap();
        let lagg_till = |nr: u8, dag: usize, aven_stangt, pa| {
            let mut dagar = [false; 7];
            dagar[dag] = true;
            let schema = Schema {
                id: String::new(),
                namn: String::new(),
                pa,
                dagar,
                timme: nr / 12,
                minut: nr % 12 * 5,
                aven_stangt,
                kopiera: true,
                riktning: Riktning::BadaHall,
                notis: false,
            };
            schema::spara(&lager, "Prov", schema).unwrap();
        };
        assert!(tider(&lager).unwrap().is_empty());
        for nr in 0..50 {
            lagg_till(nr, 0, true, true);
        }
        // Samma klockslag en annan dag, ett pausat och ett som kräver fönstret.
        lagg_till(0, 6, true, true);
        lagg_till(200, 0, true, false);
        lagg_till(201, 0, false, true);
        let svar = tider(&lager).unwrap();
        assert_eq!(svar.iter().map(Vec::len).collect::<Vec<_>>(), [48, 2]);
        let mandag_sondag = [true, false, false, false, false, false, true];
        assert_eq!(svar[0][0], ((0, 0), mandag_sondag));
        assert_eq!(svar[1][1].0, (4, 5));
    }
}
