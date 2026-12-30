//! Notiserna i Windows när ett schema körs: en som visar hur långt körningen
//! har kommit, och en ny när den är klar. Kan Windows inte visa dem körs
//! schemat som vanligt ändå.

#![allow(unsafe_code)]

use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use karna::skriv;
use karna::text::{Sprak, Text};
use tjanst::lager::Lager;
use tjanst::schema::{Forlopp, Korning, Parkorning, Riktning, Schema, Steg};
use windows::core::{h, w, IInspectable, Result, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
use windows::UI::Notifications::{
    NotificationData, ToastNotification, ToastNotificationManager, ToastNotifier,
};

/// Namnet som Windows känner igen programmet på. Samma som i tauri.conf.json.
const PROGRAM: &HSTRING = h!("se.bildsynk.app");
const BILD: &[u8] = include_bytes!("../icons/notis.png");
const BILDFIL: &str = "notis.png";
/// Filen med språket som är valt i fönstret.
pub const SPRAK: &str = "sprak.txt";
/// Så ofta ändras notisen som mest.
const PAUS: Duration = Duration::from_secs(1);
/// Windows tillåter inte längre märkningar.
const MAX_MARKNING: usize = 64;

type VidKlick = Box<dyn Fn(&str) + Send + Sync>;

/// Det som händer när användaren klickar på en notis.
static KLICK: OnceLock<VidKlick> = OnceLock::new();
/// Notiserna som går att klicka på. En notis som har släppts svarar inte.
static VISADE: Mutex<Vec<(HSTRING, ToastNotification)>> = Mutex::new(Vec::new());

/// Anropar `gor` när användaren klickar på en notis, med körningens id. Det är
/// tomt om det inte finns någon rapport. Fungerar bara så länge programmet körs.
pub fn vid_klick(gor: impl Fn(&str) + Send + Sync + 'static) {
    let _ = KLICK.set(Box::new(gor));
}

/// Om någon notis väntar på ett klick.
pub fn finns() -> bool {
    !VISADE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty()
}

/// Notisen för ett schema som körs.
pub struct Notis {
    namn: String,
    sprak: Sprak,
    markning: HSTRING,
    visare: Option<ToastNotifier>,
    senast: Mutex<Option<(Instant, [String; 3])>>,
}

impl Notis {
    /// Visar att schemat har startat, och vad det gör. Med `pa` av visas inget.
    pub fn borja(lager: &Lager, schema: &Schema, profil: &str) -> Self {
        let sprak = match lager.text(SPRAK).as_deref() {
            Ok("en") => Sprak::En,
            _ => Sprak::Sv,
        };
        let namn = match &*schema.namn {
            "" => skriv!(
                sprak,
                "{} kl. {:02}:{:02}",
                "{} at {:02}:{:02}",
                profil,
                schema.timme,
                schema.minut
            ),
            namn => namn.to_owned(),
        };
        let visare = schema.notis.then(|| anmal(lager).ok()).flatten();
        let ut = Self {
            namn,
            sprak,
            markning: schema
                .id
                .chars()
                .take(MAX_MARKNING)
                .collect::<String>()
                .into(),
            visare,
            senast: Mutex::new(None),
        };
        let _ = ut.visa_forlopp(schema);
        ut
    }

    fn visa_forlopp(&self, schema: &Schema) -> Result<()> {
        let rubrik = skriv!(self.sprak, "{} körs nu", "{} is running", self.namn);
        let stapel = r#"<progress value="{andel}" valueStringOverride="{antal}" status="{steg}"/>"#;
        let notis = self.notis(&[&rubrik, vad(schema).pa(self.sprak)], stapel, true)?;
        notis.SetData(&data(&falt(&Forlopp::default(), self.sprak))?)?;
        // Kraschar datorn ska notisen inte stå kvar.
        notis.SetExpiresOnReboot(true)?;
        self.visa(notis, "")
    }

    fn notis(&self, rader: &[&str], mer: &str, tyst: bool) -> Result<ToastNotification> {
        let dokument = XmlDocument::new()?;
        dokument.LoadXml(&HSTRING::from(xml(rader, mer, tyst)))?;
        let notis = ToastNotification::CreateToastNotification(&dokument)?;
        // En notis med samma märkning ersätter den förra.
        notis.SetTag(&self.markning)?;
        Ok(notis)
    }

    fn visa(&self, notis: ToastNotification, korning: &str) -> Result<()> {
        let Some(visare) = &self.visare else {
            return Ok(());
        };
        let korning = korning.to_owned();
        let klick = TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, _| {
            if let Some(gor) = KLICK.get() {
                gor(&korning);
            }
            Ok(())
        });
        notis.Activated(&klick)?;
        visare.Show(&notis)?;
        let mut visade = VISADE.lock().unwrap_or_else(PoisonError::into_inner);
        visade.retain(|(markning, _)| *markning != self.markning);
        visade.push((self.markning.clone(), notis));
        Ok(())
    }

    /// Ändrar notisen på plats. Har användaren stängt den kommer den inte igen.
    pub fn uppdatera(&self, forlopp: &Forlopp) {
        let (Some(visare), Ok(mut senast)) = (&self.visare, self.senast.lock()) else {
            return;
        };
        let nytt = falt(forlopp, self.sprak);
        if (senast.as_ref()).is_some_and(|(nar, da)| nar.elapsed() < PAUS || *da == nytt) {
            return;
        }
        let _ = data(&nytt).and_then(|data| visare.UpdateWithTag(&data, &self.markning));
        *senast = Some((Instant::now(), nytt));
    }

    /// En ny notis som säger hur det gick.
    pub fn klar(&self, korning: &Korning) {
        if self.visare.is_none() {
            return;
        }
        let [rubrik, text] = resultat(&self.namn, korning, self.sprak);
        let _ = (self.notis(&[&rubrik, &text], "", false))
            .and_then(|notis| self.visa(notis, &korning.id));
    }
}

/// Talar om för Windows vad programmet heter. Det enda Pixynk skriver i
/// registret, och bara för den inloggade användaren.
fn anmal(lager: &Lager) -> Result<ToastNotifier> {
    let bild = lager.plats(BILDFIL);
    if !bild.is_file() {
        let _ = lager.skriv_fil(BILDFIL, BILD);
    }
    let bild = HSTRING::from(bild.as_os_str());
    for (falt, varde) in [(w!("DisplayName"), h!("Pixynk")), (w!("IconUri"), &bild)] {
        // En tom nolla sist, som registret vill ha den.
        let mut text: Vec<u16> = varde.to_vec();
        text.push(0);
        // SAFETY: Pekaren och längden hör till `text`, som lever under anropet.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Classes\AppUserModelId\se.bildsynk.app"),
                falt,
                REG_SZ.0,
                Some(text.as_ptr().cast()),
                (text.len() * 2) as u32,
            )
        }
        .ok()?;
    }
    ToastNotificationManager::CreateToastNotifierWithId(PROGRAM)
}

fn data(falt: &[String; 3]) -> Result<NotificationData> {
    let data = NotificationData::new()?;
    let varden = data.Values()?;
    for (namn, varde) in ["andel", "antal", "steg"].iter().zip(falt) {
        varden.Insert(&HSTRING::from(*namn), &HSTRING::from(varde))?;
    }
    Ok(data)
}

fn xml(rader: &[&str], mer: &str, tyst: bool) -> String {
    let rader: String = (rader.iter())
        .map(|rad| format!("<text>{}</text>", sakra(rad)))
        .collect();
    let ljud = if tyst {
        r#"<audio silent="true"/>"#
    } else {
        ""
    };
    format!(
        r#"<toast><visual><binding template="ToastGeneric">{rader}{mer}</binding></visual>{ljud}</toast>"#
    )
}

/// Namn kan innehålla tecken som betyder något i XML, eller inte får finnas där.
fn sakra(text: &str) -> String {
    let mut ut = String::new();
    for tecken in text.chars() {
        match tecken {
            '&' => ut.push_str("&amp;"),
            '<' => ut.push_str("&lt;"),
            '>' => ut.push_str("&gt;"),
            tecken if tecken.is_control() => ut.push(' '),
            tecken => ut.push(tecken),
        }
    }
    ut
}

fn vad(schema: &Schema) -> Text {
    if !schema.kopiera {
        return Text::ny(
            "Jämför bara. Kopierar inget.",
            "Compares only. Copies nothing.",
        );
    }
    match schema.riktning {
        Riktning::TillMalet => Text::ny(
            "Källa → Mål. Fyller på det som saknas i Mål.",
            "Source → Target. Fills in what is missing in Target.",
        ),
        Riktning::BadaHall => Text::ny(
            "Källa ⇄ Mål. För över nytt, ändringar och raderingar åt båda håll.",
            "Source ⇄ Target. Transfers new files, changes and deletions both ways.",
        ),
    }
}

/// Andelen, texten till höger och steget under stapeln.
fn falt(f: &Forlopp, sprak: Sprak) -> [String; 3] {
    let andel = match f.steg {
        Steg::Jamfor => f.andel.map(|andel| f64::from(andel) / 1000.0),
        Steg::Forbereder => None,
        _ if f.alla_byte > 0 => Some(f.byte as f64 / f.alla_byte as f64),
        _ => Some(f.filer as f64 / f.alla_filer.max(1) as f64),
    };
    let steg = match f.steg {
        Steg::Jamfor => sprak.valj("Jämför mapparna", "Comparing the folders"),
        Steg::Forbereder => sprak.valj("Förbereder", "Preparing"),
        Steg::Kopierar => sprak.valj("Kopierar", "Copying"),
        Steg::Verifierar => sprak.valj("Verifierar kopiorna", "Verifying the copies"),
        Steg::Rensar => sprak.valj("Flyttar till papperskorgen", "Moving to the recycle bin"),
    };
    let antal = match f.steg {
        Steg::Jamfor | Steg::Forbereder => {
            andel.map_or(String::new(), |del| format!("{:.0} %", del * 100.0))
        }
        _ => skriv!(sprak, "{} av {}", "{} of {}", f.filer, f.alla_filer),
    };
    let andel = andel.map_or("indeterminate".to_owned(), |del| {
        format!("{:.3}", del.min(1.0))
    });
    [andel, antal, steg.to_owned()]
}

/// Rubriken och texten när körningen är klar.
fn resultat(namn: &str, korning: &Korning, sprak: Sprak) -> [String; 2] {
    let rubrik = if korning.pausad.is_some() {
        skriv!(sprak, "{namn} är pausat", "{namn} is paused")
    } else if korning.titta() {
        skriv!(
            sprak,
            "{namn} behöver ses över",
            "{namn} needs your attention"
        )
    } else {
        skriv!(sprak, "{namn} är klart", "{namn} is done")
    };
    let summa = |falt: fn(&Parkorning) -> usize| korning.par.iter().map(falt).sum::<usize>();
    let besked = korning.par.iter().filter(|par| par.titta);
    let mut delar: Vec<_> = (besked.filter_map(|par| par.besked.as_ref()))
        .map(|text| text.pa(sprak).to_owned())
        .take(1)
        .collect();
    let mut rakna = |antal: usize, sv: [&str; 2], en: &str| {
        if antal > 0 {
            let sv = sv[usize::from(antal != 1)];
            delar.push(format!("{antal} {}", sprak.valj(sv, en)));
        }
    };
    rakna(
        summa(|p| p.kopierade),
        ["fil kopierad", "filer kopierade"],
        "copied",
    );
    rakna(
        summa(|p| p.slangda),
        ["fil lagd i papperskorgen", "filer lagda i papperskorgen"],
        "moved to the recycle bin",
    );
    rakna(
        summa(|p| p.nya_mappar),
        ["tom mapp skapad", "tomma mappar skapade"],
        "empty folders created",
    );
    rakna(
        summa(|p| p.borttagna_mappar),
        ["tom mapp borttagen", "tomma mappar borttagna"],
        "empty folders removed",
    );
    rakna(
        summa(|p| p.overifierade),
        [
            "fil kopierad men inte verifierad",
            "filer kopierade men inte verifierade",
        ],
        "copied but not verified",
    );
    rakna(
        summa(|p| p.misslyckade),
        ["fil gick inte", "filer gick inte"],
        "failed",
    );
    rakna(
        summa(|p| p.vantar + p.raderade),
        ["fil väntar på dig", "filer väntar på dig"],
        "waiting for you",
    );
    if delar.is_empty() {
        delar.push(
            sprak
                .valj("Inget behövde göras", "Nothing needed to be done")
                .to_owned(),
        );
    }
    [rubrik, format!("{}.", delar.join(". "))]
}

#[cfg(test)]
mod tests {
    use tjanst::schema::Paus;

    use super::*;

    #[test]
    fn notisen_sager_hur_langt_det_har_kommit() {
        let mut f = Forlopp::default();
        assert_eq!(
            falt(&f, Sprak::Sv),
            ["indeterminate", "", "Jämför mapparna"]
        );
        f.andel = Some(250);
        assert_eq!(falt(&f, Sprak::Sv)[..2], ["0.250", "25 %"]);
        f.steg = Steg::Kopierar;
        (f.filer, f.alla_filer, f.byte, f.alla_byte) = (3, 10, 50, 100);
        assert_eq!(falt(&f, Sprak::En), ["0.500", "3 of 10", "Copying"]);
        (f.steg, f.alla_byte) = (Steg::Rensar, 0);
        assert_eq!(falt(&f, Sprak::Sv)[..2], ["0.300", "3 av 10"]);
    }

    #[test]
    fn resultatet_sags_i_ord() {
        let mut korning = Korning::default();
        let text = |korning: &Korning| resultat("Kväll", korning, Sprak::Sv);
        assert_eq!(text(&korning), ["Kväll är klart", "Inget behövde göras."]);
        korning.par.push(Parkorning {
            kopierade: 1,
            slangda: 2,
            vantar: 1,
            raderade: 1,
            ..Parkorning::default()
        });
        assert_eq!(
            text(&korning)[1],
            "1 fil kopierad. 2 filer lagda i papperskorgen. 2 filer väntar på dig."
        );
        korning.par[0].titta = true;
        korning.par[0].besked = Some(Text::ny("Källa är tom", "Source is empty"));
        let [rubrik, texten] = text(&korning);
        assert_eq!(rubrik, "Kväll behöver ses över");
        assert!(texten.starts_with("Källa är tom. 1 fil kopierad."));
        korning.par[0].overifierade = 3;
        korning.pausad = Some(Paus::default());
        let [rubrik, texten] = text(&korning);
        assert_eq!(rubrik, "Kväll är pausat");
        assert!(texten.contains("3 filer kopierade men inte verifierade."));
    }

    #[test]
    fn namnet_kan_inte_andra_notisen() {
        let text = xml(&["<b>&\u{7}"], "", true);
        assert!(text.contains("<text>&lt;b&gt;&amp; </text>"), "{text}");
    }
}
