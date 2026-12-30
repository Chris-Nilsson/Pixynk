//! Kör schemat: jämför mapparna i en profil och för över filer.
//!
//! Från Källa till Mål kopieras bara det som saknas i Mål. Åt båda håll förs
//! också ändringar och raderingar över. Filen som ersätts eller är raderad på
//! den andra sidan hamnar alltid i papperskorgen, och bara om den är tillåten.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use karna::plan::Till;
use karna::text::Text;
use karna::volym::enheter;
use serde::Serialize;
use tauri::State;
use tjanst::korning::{self, Sammanfattning, Styrning, Svar, Utfall};
use tjanst::korningar::{self, Korningspost};
use tjanst::minne::Kanda;
use tjanst::planering::Val;
use tjanst::profil::{Mappar, Profil};
use tjanst::schema::{
    self, stoppad, Anda, Arbete, Forlopp, Korning, Pagaende, Parfiler, Parkorning, Paus, Riktning,
    Schema, Steg, Stopp, Vantar,
};

use crate::foljare::Foljare;
use crate::kommandon::{i_bakgrunden, App, Tillstand};
use crate::kopiering::{Gjorda, Kopiering};
use crate::notis::{self, Notis};
use crate::uppgift;

/// Så ofta kontrolleras om det är dags.
const PAUS: Duration = Duration::from_secs(20);
/// Så länge går det att klicka på notisen när Windows har startat programmet.
const KLICKTID: Duration = Duration::from_secs(600);
/// Så länge väntar en körning på nätverket efter att datorn har vaknat.
const VANTAN: Duration = Duration::from_secs(120);

/// Det som behövs för att köra.
#[derive(Clone)]
pub struct Korare {
    pub app: Arc<App>,
    pub kopiering: Arc<Kopiering>,
}

/// Säger till vaktaren att sluta, även om något kraschar.
struct Klar<'a>(&'a AtomicBool);

impl Drop for Klar<'_> {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

impl Korare {
    /// Kör schemat i det här programmet så länge fönstret är öppet. En tid som
    /// har varit innan dess körs inte.
    pub fn bevaka(self) {
        thread::spawn(move || {
            let oppnades = schema::minuter().unwrap_or(i64::MAX);
            loop {
                thread::sleep(PAUS);
                self.kor_alla(false, oppnades);
            }
        });
    }

    /// Kör det som är dags när Windows har startat programmet. Svarar ja om
    /// användaren behöver titta på något. Har en notis visats dröjer svaret, så
    /// att den går att klicka på. Då öppnas fönstret, och `oppet` blir sant.
    pub fn kor_fran_windows(&self, oppet: impl Fn() -> bool) -> bool {
        let mut titta = false;
        let mut slut = Instant::now();
        while !oppet() {
            match self.kor_alla(true, i64::MIN) {
                Omgang::Klart if titta || !notis::finns() || Instant::now() >= slut => {
                    return titta
                }
                Omgang::Korde(behover) => {
                    titta |= behover;
                    slut = Instant::now() + KLICKTID;
                }
                Omgang::Klart | Omgang::Upptaget => thread::sleep(PAUS),
            }
        }
        false
    }

    fn kor_alla(&self, aven_stangt: bool, tidigast: i64) -> Omgang {
        let nu = schema::minuter().unwrap_or(i64::MIN);
        let dags = schema::att_kora(&self.app.lager, aven_stangt, tidigast, nu);
        if dags.is_empty() {
            return Omgang::Klart;
        }
        let mut titta = false;
        for id in dags {
            match self.kor(&id, Anda::Nej) {
                Ok(Some(korning)) => titta |= korning.titta(),
                Ok(None) => return Omgang::Upptaget,
                // Går inget att spara skulle samma tid köras om och om igen.
                Err(_) => return Omgang::Klart,
            }
        }
        Omgang::Korde(titta)
    }

    /// `None` om ett annat schema redan körs.
    fn kor(&self, id: &str, anda: Anda) -> Result<Option<Korning>, Text> {
        let lager = &self.app.lager;
        let (profil, schema) = profil_med_schema(self, id)?;
        // Kopierar användaren just nu väntar schemat, och tiden räknas inte
        // som körd.
        if schema.kopiera && self.kopiering.upptagen() {
            return Ok(None);
        }
        let Some(pagaende) = Pagaende::borja(lager, id)? else {
            return Ok(None);
        };
        let _vaken = karna::Vaken::ny();
        let anda = pagaende.fortsatter().unwrap_or(anda);
        let styrning = Styrning::default();
        if pagaende.har_kopior_att_verifiera() {
            styrning.efter_paus();
        }
        let foljare = Foljare::ny(id);
        let notis = Notis::borja(lager, &schema, &profil.namn);
        let (stopp, klar) = (AtomicBool::new(false), AtomicBool::new(false));
        let profilnamn = profil.namn.clone();
        let (mut par, filer) = thread::scope(|trad| {
            trad.spawn(|| {
                while !klar.load(Relaxed) {
                    foljare.skriv(lager, &styrning);
                    notis.uppdatera(&foljare.nu());
                    if schema::ska_stoppa(lager).is_some() {
                        stopp.store(true, Relaxed);
                        styrning.avbryt();
                    }
                    thread::sleep(Duration::from_millis(500));
                }
            });
            let _klar = Klar(&klar);
            self.arbeta(profil, &schema, anda, (&styrning, &foljare), &stopp)
        });
        // Pausen gäller bara om något blev avbrutet.
        let blev_stoppad = |par: &Parkorning| par.besked == Some(stoppad());
        let pausad = schema::ska_stoppa(lager) == Some(Stopp::Pausa)
            && stopp.load(Relaxed)
            && par.iter().any(blev_stoppad);
        let paus = pausad.then(|| {
            for par in &mut par {
                par.besked.take_if(|besked| *besked == stoppad());
            }
            paus(&foljare.nu(), &par, anda)
        });
        let korning = pagaende.klar(par, paus)?;
        // Går det inte att spara listorna finns körningen ändå.
        let _ = schema::spara_filer(lager, id, filer.clone());
        if !korning.id.is_empty() {
            let namn = match &*schema.namn {
                "" => format!("{:02}:{:02}", schema.timme, schema.minut),
                namn => namn.to_owned(),
            };
            let post = Korningspost {
                id: korning.id.clone(),
                schema: Some(namn),
                profil: profilnamn,
                korning: korning.clone(),
            };
            let _ = korningar::spara(lager, post, filer);
        }
        notis.klar(&korning);
        Ok(Some(korning))
    }

    fn arbeta(
        &self,
        profil: Profil,
        schema: &Schema,
        anda: Anda,
        (styrning, foljare): (&Styrning, &Foljare),
        stopp: &AtomicBool,
    ) -> (Vec<Parkorning>, Vec<Parfiler>) {
        vanta_pa_mapparna(&profil, stopp);
        let par = korning::kor(
            &profil,
            &enheter(),
            &self.app.lager,
            self.app.exiftool.as_ref(),
            styrning,
        );
        let svar = Svar { profil, par };
        (0..svar.par.len())
            .map(|nr| self.par(&svar, nr, (schema, anda), foljare, stopp))
            .unzip()
    }

    fn par(
        &self,
        svar: &Svar,
        nr: usize,
        (schema, anda): (&Schema, Anda),
        foljare: &Foljare,
        stopp: &AtomicBool,
    ) -> (Parkorning, Parfiler) {
        let mappar = &svar.profil.par[nr];
        let mut ut = Parkorning {
            mappar: [&mappar.a, &mappar.b].map(|mapp| mapp.sokvag.clone()),
            ..Parkorning::default()
        };
        let s = match &svar.par[nr].utfall {
            Utfall::Klar(s) => s,
            Utfall::GickInte(fel) => {
                ut.titta = true;
                ut.besked = Some(fel.clone());
                return tomt(ut);
            }
            Utfall::Avbruten => {
                ut.besked = Some(stoppad());
                return tomt(ut);
            }
        };
        ut.jamford = true;
        ut.lika = s.ser_likadana_ut;
        ut.efterat = s.verifierade.len();
        let mut borttagna = Vec::new();
        let mut klara = BTreeSet::new();
        let mut arbete = Arbete::default();
        if schema.kopiera && !self.app.lager.tillatet(mappar).kopiering {
            ut.besked = Some(Text::ny(
                "Kopiering är inte tillåten mellan mapparna, så de är bara jämförda",
                "Copying is not allowed between the folders, so they were only compared",
            ));
        } else if schema.kopiera {
            match self.planera(s, mappar, schema, anda) {
                Ok((planen, kanda, ovanligt)) => {
                    arbete = planen;
                    if let Some(ovanligt) = ovanligt {
                        let borta = arbete.borta;
                        ut.titta = true;
                        ut.besked = Some(ovanligt);
                        let raderade = arbete.vantar.values().filter(|v| v.raderad).count();
                        ut.sparrade = arbete.kopiera.len()
                            + arbete.rensa.len()
                            + arbete.tomma.len()
                            + raderade;
                        if s.a.antal > 0 && s.b.antal > 0 {
                            ut.sparrade_raderade = borta.i_kallan + borta.i_malet;
                        }
                    } else {
                        foljare.forbered(nr + 1);
                        let kor = Kor {
                            korare: self,
                            svar,
                            nr,
                            foljare,
                            stopp,
                        };
                        (klara, borttagna) = kor.utfor(&mut ut, s, &mut arbete, &kanda);
                    }
                }
                Err(fel) => {
                    ut.titta = true;
                    ut.besked = Some(fel);
                }
            }
            // Samma innehåll på båda sidor är inget att göra något åt.
            ut.lika += arbete.lika.len();
            // Kopior åt andra hållet räknas med, men då är målet inte tomt.
            let nu = s.b.antal as usize + ut.kopierade;
            // Går det inte att spara körs schemat ändå, som första gången.
            let mal = &mappar.b.sokvag;
            let _ = schema::minns_malet(&self.app.lager, &schema.id, mal, nu);
        }
        let varfor = if ut.sparrade > 0 {
            Text::ny(
                "Raderad på den andra sidan. Väntar på ditt val.",
                "Deleted on the other side. Waits for your choice.",
            )
        } else {
            Text::ny(
                "Raderad på den andra sidan. Väntar tills allt annat har gått att föra över.",
                "Deleted on the other side. Waits until everything else has been transferred.",
            )
        };
        for val in arbete.rensa.iter().filter(|val| !klara.contains(&val.rad)) {
            let text = varfor.clone();
            (arbete.vantar.entry(val.rad)).or_insert(Vantar {
                raderad: true,
                text,
            });
        }
        if ut.sparrade == 0 && ut.misslyckade == 0 {
            for val in arbete.tomma.iter().filter(|val| !klara.contains(&val.rad)) {
                let text = Text::ny(
                    "Mappen är raderad på den andra sidan men kunde inte tas bort här. \
                     Det kan ligga dolda filer i den.",
                    "The folder is deleted on the other side but could not be removed here. \
                     There may be hidden files in it.",
                );
                (arbete.vantar.entry(val.rad)).or_insert(Vantar {
                    raderad: true,
                    text,
                });
            }
        }
        if ut.besked.is_none() && arbete.utan_korg > 0 {
            ut.besked = Some(Text::ny(
                "Tillåt papperskorgen är inte ikryssat för mapparna, så inget ersätts och inga \
                 raderingar följer med",
                "Allow the recycle bin is not ticked for the folders, so nothing is replaced and \
                 no deletions are transferred",
            ));
        }
        let kvar = |rad: &usize| !klara.contains(rad);
        let bada = |rad: &usize| s.rader[*rad].a.is_some() && s.rader[*rad].b.is_some();
        let raderade = arbete
            .vantar
            .iter()
            .filter(|(rad, v)| v.raderad && kvar(rad) && !s.rader[**rad].mapp);
        ut.raderade = raderade.count();
        ut.vantar =
            schema::skiljer(s) - klara.iter().filter(|rad| bada(rad)).count() - arbete.lika.len();
        let ensamma = klara
            .iter()
            .filter(|rad| !bada(rad) && !s.rader[**rad].mapp);
        ut.okopierade = s.bara_pa_a + s.bara_pa_b - ensamma.count() - ut.raderade;
        klara.extend(&arbete.lika);
        let mut filer = Parfiler::ny(ut.mappar.clone(), s, &arbete.vantar, &klara);
        filer.borttagna = borttagna;
        (ut, filer)
    }

    /// Vad som ska göras, och varför det i så fall ska stoppas. Minnet ändras
    /// bara om körningen får fortsätta.
    fn planera(
        &self,
        s: &Sammanfattning,
        mappar: &Mappar,
        schema: &Schema,
        anda: Anda,
    ) -> Result<(Arbete, Kanda, Option<Text>), Text> {
        let lager = &self.app.lager;
        let mut kanda = Kanda::las(lager, mappar)?;
        let namn = kanda.namn().to_owned();
        let forsta = !schema::synkat(lager, &schema.id, &namn);
        let arbete = match schema.riktning {
            Riktning::TillMalet => schema::fyll_pa(s),
            Riktning::BadaHall => {
                if forsta {
                    // Första gången kopieras bara det som saknas.
                    kanda.borja_om(s);
                }
                schema::synka(s, &kanda, lager.tillatet(mappar).papperskorg, anda)
            }
        };
        let forut = schema::i_malet(lager, &schema.id, &mappar.b.sokvag);
        let ovanligt = schema::ovanligt(s, schema.riktning, forut, arbete.borta);
        let bada_har_filer = s.a.antal > 0 && s.b.antal > 0;
        let ovanligt = ovanligt.filter(|_| match anda {
            Anda::Nej => true,
            Anda::Kopiera => false,
            Anda::Rensa => !bada_har_filer,
        });
        if ovanligt.is_none() {
            if !arbete.lika.is_empty() {
                let rader = arbete.lika.iter().map(|nr| &s.rader[*nr]);
                let bada = rader.filter_map(|rad| Some([rad.a.as_ref()?, rad.b.as_ref()?]));
                kanda.lika(lager, bada)?;
            }
            match schema.riktning {
                // Slås åt båda håll på igen börjar det om.
                Riktning::TillMalet => schema::minns_synkat(lager, &schema.id, &namn, false)?,
                Riktning::BadaHall if forsta => {
                    kanda.spara(lager)?;
                    schema::minns_synkat(lager, &schema.id, &namn, true)?;
                }
                Riktning::BadaHall => {}
            }
        }
        Ok((arbete, kanda, ovanligt))
    }
}

/// Ett par som schemat för över filer mellan.
struct Kor<'a> {
    korare: &'a Korare,
    svar: &'a Svar,
    nr: usize,
    foljare: &'a Foljare,
    stopp: &'a AtomicBool,
}

impl Kor<'_> {
    /// Kopierar först. Bara om allt gick bra läggs det som är raderat på den
    /// andra sidan i papperskorgen, så att en flyttad bild alltid finns kvar
    /// någonstans. Ger raderna som är klara.
    fn utfor(
        &self,
        ut: &mut Parkorning,
        s: &Sammanfattning,
        arbete: &mut Arbete,
        kanda: &Kanda,
    ) -> (BTreeSet<usize>, Vec<(Till, String)>) {
        let mut klara = BTreeSet::new();
        let borttagna = self.steg(ut, s, arbete, kanda, &mut klara);
        (klara, borttagna.unwrap_or_default())
    }

    /// Ger de tomma mapparna som togs bort. `None` om det inte kom så långt.
    fn steg(
        &self,
        ut: &mut Parkorning,
        s: &Sammanfattning,
        arbete: &mut Arbete,
        kanda: &Kanda,
        klara: &mut BTreeSet<usize>,
    ) -> Option<Vec<(Till, String)>> {
        let stoppat = || self.stopp.load(Relaxed);
        let fortsatt = || !stoppat();
        let lager = &self.korare.app.lager;
        let kopiering = &self.korare.kopiering;
        // Har användaren börjat kopiera under jämförelsen väntar schemat.
        while !arbete.kopiera.is_empty() && kopiering.upptagen() && !stoppat() {
            thread::sleep(Duration::from_secs(2));
        }
        let kopierat = match arbete.kopiera.len() {
            0 => Ok(Gjorda::default()),
            _ if stoppat() => Err(stoppad()),
            _ => kopiering.kopiera_sjalv(
                lager,
                self.svar,
                self.nr,
                arbete.kopiera.clone(),
                self.foljare,
                &fortsatt,
            ),
        };
        let kopierat = self.klart(ut, kopierat)?;
        let ersatter = |rad: &usize| s.rader[*rad].a.is_some() && s.rader[*rad].b.is_some();
        ut.overifierade = kopierat.overifierade.len();
        ut.overifierade_ersatta = kopierat.overifierade.iter().filter(|r| ersatter(r)).count();
        // De ligger på plats, så de varken saknas eller väntar på användaren.
        klara.extend(&kopierat.overifierade);
        for rad in kopierat.klara {
            let raden = &s.rader[rad];
            if raden.mapp {
                ut.nya_mappar += 1;
            } else {
                ut.kopierade += 1;
                ut.ersatta += usize::from(ersatter(&rad));
            }
            klara.insert(rad);
        }
        let rapport = Some(kopierat.rapport).filter(|rapport| !rapport.is_empty());
        ut.rapporter.extend(rapport);
        if ut.misslyckade + ut.overifierade > 0 || stoppat() {
            // Är inget kvar att kopiera kan raderingarna vara det.
            if stoppat() {
                ut.besked = Some(stoppad());
            }
            return None;
        }
        if !arbete.rensa.is_empty() {
            while kopiering.upptagen() && !stoppat() {
                thread::sleep(Duration::from_secs(2));
            }
            let rensat = kopiering.rensa_sjalv(
                lager,
                self.svar,
                self.nr,
                &arbete.rensa,
                self.foljare,
                &fortsatt,
            );
            let rensat = self.klart(ut, rensat)?;
            ut.slangda = rensat.klara.len();
            klara.extend(rensat.klara);
            ut.rapporter.push(rensat.rapport);
        }
        let tomma = tomma(s, arbete, klara, kanda);
        match kopiering.ta_bort_mappar(lager, self.svar, self.nr, &tomma) {
            Ok(borta) => {
                ut.borttagna_mappar = borta.len();
                let togs_bort = |val: &&Val| {
                    let rad = &s.rader[val.rad];
                    let plats = rad.a.as_ref().or(rad.b.as_ref()).map(|v| v.plats.as_path());
                    (borta.iter()).any(|(_, mapp)| plats == Some(Path::new(mapp)))
                };
                klara.extend(arbete.tomma.iter().filter(togs_bort).map(|val| val.rad));
                Some(borta)
            }
            Err(fel) => {
                ut.besked = ut.besked.take().or(Some(fel));
                None
            }
        }
    }

    /// Räknar in hur det gick. `None` om inget gick att göra.
    fn klart(&self, ut: &mut Parkorning, svar: Result<Gjorda, Text>) -> Option<Gjorda> {
        let stoppat = self.stopp.load(Relaxed);
        match svar {
            Ok(gjorda) => {
                ut.misslyckade += gjorda.misslyckade;
                if !stoppat {
                    ut.misslyckade += gjorda.hann_inte + gjorda.overifierade.len();
                }
                if stoppat {
                    ut.besked = Some(stoppad());
                } else {
                    ut.titta |= ut.misslyckade > 0;
                }
                Some(gjorda)
            }
            Err(fel) => {
                ut.titta |= !stoppat;
                ut.besked = Some(fel);
                None
            }
        }
    }
}

/// Mapparna som kan ha blivit tomma, eller redan var det, och som har funnits på
/// båda sidor. Kopieringen kontrollerar att de är tomma.
fn tomma(
    s: &Sammanfattning,
    arbete: &Arbete,
    klara: &BTreeSet<usize>,
    kanda: &Kanda,
) -> Vec<(Till, String)> {
    let rensade = arbete.rensa.iter().filter(|val| klara.contains(&val.rad));
    let mut mappar = BTreeSet::new();
    for val in rensade.chain(&arbete.tomma) {
        let rad = &s.rader[val.rad];
        let Some(plats) = rad.a.as_ref().or(rad.b.as_ref()).map(|v| &v.plats) else {
            continue;
        };
        for mapp in plats.ancestors().skip(usize::from(!rad.mapp)) {
            if let (true, Some(mapp)) = (kanda.har_mapp(mapp), mapp.to_str()) {
                mappar.insert((val.till, mapp.to_owned()));
            }
        }
    }
    mappar.into_iter().collect()
}

enum Omgang {
    /// Inget är dags.
    Klart,
    /// Om användaren behöver titta på något.
    Korde(bool),
    Upptaget,
}

/// Ett par som inte gick att jämföra, eller inte hann bli jämfört.
fn tomt(ut: Parkorning) -> (Parkorning, Parfiler) {
    let filer = Parfiler {
        mappar: ut.mappar.clone(),
        ..Parfiler::default()
    };
    (ut, filer)
}

/// Var körningen var när användaren pausade den.
fn paus(forlopp: &Forlopp, par: &[Parkorning], anda: Anda) -> Paus {
    let mut forlopp = forlopp.clone();
    // Pausen kan slå till när allt är kopierat men inget är läst än. Förloppet
    // hinner inte alltid med, så det som hände avgör.
    let kopierade = (forlopp.par.checked_sub(1))
        .and_then(|nr| par.get(nr))
        .map_or(0, |par| par.overifierade + par.kopierade + par.nya_mappar);
    if forlopp.steg == Steg::Kopierar && kopierade.max(forlopp.filer) >= forlopp.alla_filer {
        (forlopp.steg, forlopp.filer, forlopp.byte) = (Steg::Verifierar, 0, 0);
    }
    let jamfor = forlopp.steg == Steg::Jamfor;
    Paus {
        nar: schema::klockan(),
        steg: forlopp.steg,
        par: forlopp.par,
        antal_par: forlopp.antal_par,
        filer: match jamfor {
            true => 0,
            false => forlopp.alla_filer.saturating_sub(forlopp.filer),
        },
        byte: match jamfor {
            true => 0,
            false => forlopp.alla_byte.saturating_sub(forlopp.byte),
        },
        // Det som hann kopieras verifieras när körningen fortsätter.
        att_verifiera: match forlopp.steg {
            Steg::Kopierar => forlopp.filer,
            _ => 0,
        },
        verifiera_byte: match forlopp.steg {
            Steg::Kopierar => forlopp.byte,
            _ => 0,
        },
        anda,
    }
}

fn profil_med_schema(korare: &Korare, id: &str) -> Result<(Profil, Schema), Text> {
    for profil in korare.app.lager.profiler()? {
        if let Some(schema) = profil.scheman.iter().find(|schema| schema.id == id) {
            let schema = schema.clone();
            return Ok((profil, schema));
        }
    }
    Err(Text::ny(
        "Schemat finns inte längre",
        "The schedule no longer exists",
    ))
}

/// Nätverket kan dröja en stund när datorn nyss har vaknat.
fn vanta_pa_mapparna(profil: &Profil, stopp: &AtomicBool) {
    let borjade = Instant::now();
    let finns = |par: &Mappar| {
        let enheter = enheter();
        [&par.a, &par.b]
            .iter()
            .all(|mapp| korning::oppna(mapp, &enheter, &mut Vec::new()).is_ok())
    };
    while !profil.par.iter().all(finns) {
        if borjade.elapsed() > VANTAN || stopp.load(Relaxed) {
            return;
        }
        thread::sleep(Duration::from_secs(2));
    }
}

/// Det som fönstret visar om ett schema.
#[derive(Serialize)]
pub struct Schemavy {
    schema: Schema,
    profil: String,
    nasta: Option<String>,
    senaste: Option<Korning>,
    /// Om användaren har öppnat schemat sedan den senaste körningen.
    sedd: bool,
    kors: bool,
}

#[derive(Serialize)]
pub struct Schemalista {
    scheman: Vec<Schemavy>,
    /// Något som gör att ett schema inte körs.
    varning: Option<Text>,
    /// Hur långt schemat som körs just nu har kommit.
    forlopp: Option<Forlopp>,
}

/// Frågar Windows om uppgifterna finns kvar bara om `kontrollera`.
fn lista(app: &App, kontrollera: bool) -> Result<Schemalista, Text> {
    let kors = schema::kors(&app.lager);
    let forlopp = kors.then(|| schema::forlopp(&app.lager)).flatten();
    // En tidigare körning kan ha avbrutits utan att bli klar.
    let ar_den = |id: &str| forlopp.as_ref().is_none_or(|forlopp| forlopp.id == id);
    let nu = schema::minuter();
    let mut scheman = Vec::new();
    for profil in app.lager.profiler()? {
        for schema in profil.scheman {
            let senaste = schema::senaste(&app.lager, &schema.id);
            let (senaste, sedd) = senaste.map_or((None, true), |(k, sedd)| (Some(k), sedd));
            scheman.push(Schemavy {
                nasta: (nu.and_then(|nu| schema.nasta(nu))).map(schema::som_text),
                kors: kors
                    && ar_den(&schema.id)
                    && senaste
                        .as_ref()
                        .is_some_and(|k| k.klar.is_none() && k.pausad.is_none()),
                profil: profil.namn.clone(),
                schema,
                senaste,
                sedd,
            });
        }
    }
    let saknas = kontrollera && uppgift::saknas(&app.lager);
    Ok(Schemalista {
        scheman,
        forlopp,
        varning: saknas.then(|| {
            Text::ny(
                "En tid saknas i Windows Schemaläggaren, så inget körs när Pixynk är stängt. \
                 Stäng av ett schema och slå på det igen, så läggs alla tider in på nytt",
                "A time is missing from the Windows Task Scheduler, so nothing runs while \
                 Pixynk is closed. Turn off a schedule and turn it on again to add all times again",
            )
        }),
    })
}

/// Lägger in ändringen i Windows och svarar med hur det blev.
fn andrat(app: &App) -> Result<Schemalista, Text> {
    uppgift::uppdatera(&app.lager, true)?;
    lista(app, true)
}

#[tauri::command]
pub async fn scheman(app: Tillstand<'_>, kontrollera: bool) -> Result<Schemalista, Text> {
    i_bakgrunden(&app, move |app| lista(app, kontrollera)).await
}

/// Sparar ett schema. Svarar med dess id och alla scheman.
#[tauri::command]
pub async fn spara_schema(
    app: Tillstand<'_>,
    profil: String,
    schema: Schema,
) -> Result<(String, Schemalista), Text> {
    i_bakgrunden(&app, move |app| {
        let id = schema::spara(&app.lager, &profil, schema)?;
        Ok((id, andrat(app)?))
    })
    .await
}

#[tauri::command]
pub async fn pausa_schema(app: Tillstand<'_>, id: String, pa: bool) -> Result<Schemalista, Text> {
    i_bakgrunden(&app, move |app| {
        schema::satt_pa(&app.lager, &id, pa)?;
        andrat(app)
    })
    .await
}

#[tauri::command]
pub async fn radera_schema(app: Tillstand<'_>, id: String) -> Result<Schemalista, Text> {
    i_bakgrunden(&app, move |app| {
        schema::radera(&app.lager, &id)?;
        andrat(app)
    })
    .await
}

/// Kör ett schema nu, i bakgrunden. `anda` är svaret när den förra körningen
/// stoppades av något ovanligt.
#[tauri::command]
pub async fn kor_schema(
    app: Tillstand<'_>,
    korare: State<'_, Korare>,
    id: String,
    anda: Anda,
) -> Result<(), Text> {
    let korare = korare.inner().clone();
    i_bakgrunden(&app, move |_| match korare.kor(&id, anda)? {
        Some(_) => Ok(()),
        None if !schema::kors(&korare.app.lager) => Err(Text::ny(
            "En kopiering, en ångring eller en ändring i papperskorgen pågår. Kör schemat när den är klar",
            "A copying, an undo or a change in the recycle bin is running. Run the schedule when it has finished",
        )),
        None => Err(Text::ny(
            "Ett schema körs redan",
            "A schedule is already running",
        )),
    })
    .await
}

/// Stoppar körningen, eller pausar den så att `kor_schema` fortsätter den. En
/// körning som redan är pausad avslutas.
#[tauri::command]
pub async fn stoppa_schema(app: Tillstand<'_>, id: String, pausa: bool) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| {
        let senaste = schema::senaste(&app.lager, &id);
        if senaste.is_some_and(|(korning, _)| korning.pausad.is_some()) {
            return schema::avsluta_pausad(&app.lager, &id);
        }
        let stopp = if pausa { Stopp::Pausa } else { Stopp::Stoppa };
        schema::stoppa(&app.lager, stopp)
    })
    .await
}

#[tauri::command]
pub async fn schema_sett(app: Tillstand<'_>, id: String) -> Result<(), Text> {
    i_bakgrunden(&app, move |app| schema::sedd(&app.lager, &id)).await
}

/// Filerna från den senaste körningen som inte är kopierade.
#[tauri::command]
pub async fn schemats_filer(app: Tillstand<'_>, id: String) -> Result<Vec<Parfiler>, Text> {
    i_bakgrunden(&app, move |app| Ok(schema::filer(&app.lager, &id))).await
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use testdata::{Testmapp, AR_2010, AR_2025};
    use tjanst::lager::Lager;
    use tjanst::profil::Mapp;

    use tjanst::schema::Slag;

    use super::*;

    struct Prov {
        mapp: Testmapp,
        korare: Korare,
        par: Mappar,
        id: String,
    }

    impl Prov {
        fn ny(riktning: Riktning) -> Self {
            let mapp = Testmapp::ny();
            let sida = |namn: &str| Mapp {
                sokvag: mapp.mapp(namn).display().to_string(),
                volym: None,
            };
            let par = Mappar {
                a: sida("Källa"),
                b: sida("Mål"),
                urval: BTreeMap::new(),
            };
            let lager = Lager::ny(mapp.rot().join("App"));
            let profil = Profil {
                namn: "Prov".to_owned(),
                par: vec![par.clone()],
                ..Profil::ny()
            };
            lager.spara(profil, None).unwrap();
            let schema = Schema {
                id: String::new(),
                namn: String::new(),
                pa: true,
                dagar: [true; 7],
                timme: 12,
                minut: 0,
                aven_stangt: true,
                kopiera: true,
                riktning,
                notis: false,
            };
            let id = schema::spara(&lager, "Prov", schema).unwrap();
            let rclone = std::env::var_os("BILDSYNK_RCLONE").expect("BILDSYNK_RCLONE saknas");
            let loggar = mapp.rot().join("Loggar");
            let korare = Korare {
                app: App::ny(lager.clone(), None),
                kopiering: Kopiering::ny(rclone.into(), loggar, lager),
            };
            Self {
                mapp,
                korare,
                par,
                id,
            }
        }

        fn kor(&self) -> Parkorning {
            self.kor_anda(Anda::Nej)
        }

        fn kor_anda(&self, anda: Anda) -> Parkorning {
            let korning = self.korare.kor(&self.id, anda).unwrap().unwrap();
            assert!(korning.klar.is_some());
            korning.par.into_iter().next().unwrap()
        }

        fn finns(&self, fil: &str) -> bool {
            self.mapp.rot().join(fil).is_file()
        }
    }

    #[test]
    fn forsta_gangen_kopieras_bara_nya_filer_och_bara_dar_det_ar_tillatet() {
        let p = Prov::ny(Riktning::BadaHall);
        (p.mapp)
            .skriv(r"Källa\lika.jpg", b"lika", AR_2010)
            .skriv(r"Mål\lika.jpg", b"lika", AR_2010)
            .skriv(r"Källa\skiljer.jpg", b"ett", AR_2010)
            .skriv(r"Mål\skiljer.jpg", b"annat", AR_2025)
            .skriv(r"Källa\2026\ny.jpg", b"ny i kallan", AR_2010)
            .skriv(r"Mål\ny.jpg", b"ny i malet", AR_2010);
        let nekad = p.kor();
        assert_eq!((nekad.kopierade, nekad.okopierade, nekad.vantar), (0, 2, 1));
        assert!(nekad.besked.unwrap().sv.contains("inte tillåten"));
        assert!(!p.finns(r"Mål\2026\ny.jpg") && !nekad.titta);

        p.korare.app.lager.tillat_kopiering(&p.par, true).unwrap();
        let svar = p.kor();
        assert_eq!(svar.besked, None);
        assert_eq!((svar.kopierade, svar.misslyckade), (2, 0));
        assert_eq!((svar.lika, svar.okopierade, svar.vantar), (1, 0, 1));
        assert!(!svar.rapporter.is_empty() && !svar.titta);
        assert!(p.finns(r"Mål\2026\ny.jpg") && p.finns(r"Källa\ny.jpg"));
        let skiljer = p.mapp.rot().join(r"Mål\skiljer.jpg");
        assert_eq!(std::fs::read(skiljer).unwrap(), b"annat");
        assert_eq!(p.kor().lika, 3);
    }

    #[test]
    fn ett_tomt_mal_fylls_forsta_gangen_men_inte_om_det_har_tomts() {
        let p = Prov::ny(Riktning::TillMalet);
        p.korare.app.lager.tillat_kopiering(&p.par, true).unwrap();
        assert_eq!(p.kor().besked, None);
        p.mapp.skriv(r"Källa\a.jpg", b"a", AR_2010);
        let svar = p.kor();
        assert_eq!((svar.kopierade, svar.besked, svar.titta), (1, None, false));
        assert!(p.finns(r"Mål\a.jpg"));

        p.mapp.skriv(r"Mål\b.jpg", b"i b", AR_2010);
        assert_eq!(p.kor().okopierade, 1);
        assert!(!p.finns(r"Källa\b.jpg"));

        for fil in ["a.jpg", "b.jpg"] {
            p.mapp.ta_bort(&format!(r"Mål\{fil}"));
        }
        // Spärren släpper inte av sig själv nästa gång.
        for _ in 0..2 {
            let svar = p.kor();
            assert!(svar.titta && svar.besked.unwrap().sv.starts_with("Mål är tomt"));
            assert_eq!((svar.kopierade, svar.sparrade), (0, 1));
        }
        let svar = p.kor_anda(Anda::Kopiera);
        assert_eq!((svar.kopierade, svar.sparrade, svar.titta), (1, 0, false));
        assert_eq!(p.kor().lika, 1);
    }

    #[test]
    fn at_bada_hall_foljer_andringar_och_raderingar_med() {
        let p = Prov::ny(Riktning::BadaHall);
        let lager = &p.korare.app.lager;
        lager.tillat_kopiering(&p.par, true).unwrap();
        (p.mapp)
            .skriv(r"Källa\Åre\a.txt", b"a", AR_2010)
            .skriv(r"Källa\b.txt", b"bb", AR_2010)
            .skriv(r"Mål\c.txt", b"ccc", AR_2010)
            .mapp(r"Källa\Tom");
        let svar = p.kor();
        assert_eq!((svar.kopierade, svar.nya_mappar), (3, 1));

        p.mapp.ta_bort(r"Mål\Åre\a.txt");
        p.mapp.ta_bort_mapp(r"Mål\Åre");
        p.mapp.ta_bort(r"Källa\c.txt");
        p.mapp.ta_bort_mapp(r"Mål\Tom");
        (p.mapp)
            .skriv(r"Mål\b.txt", b"ny b", AR_2025)
            .skriv(r"Mål\ny.txt", b"dddd", AR_2010);
        // Utan papperskorgen kopieras bara det nya, och resten väntar.
        let svar = p.kor();
        assert_eq!((svar.kopierade, svar.ersatta, svar.slangda), (1, 0, 0));
        assert_eq!((svar.raderade, svar.vantar, svar.okopierade), (2, 1, 0));
        assert!(!svar.titta && svar.besked.unwrap().sv.contains("Tillåt papperskorgen"));
        assert!(!p.finns(r"Mål\Åre\a.txt") && !p.finns(r"Källa\c.txt"));
        assert!(p.finns(r"Källa\ny.txt") && p.finns(r"Källa\Åre\a.txt"));
        let filer = schema::filer(lager, &p.id);
        let grupper: Vec<_> = (filer[0].grupper.iter())
            .map(|grupp| (grupp.slag, grupp.antal))
            .collect();
        assert_eq!(grupper, [(Slag::Raderad, 3), (Slag::Skiljer, 1)]);

        lager.tillat_papperskorg(&p.par, true).unwrap();
        let svar = p.kor();
        assert_eq!((svar.kopierade, svar.ersatta, svar.slangda), (1, 1, 2));
        assert_eq!((svar.raderade, svar.vantar, svar.misslyckade), (0, 0, 0));
        assert_eq!((svar.besked, svar.titta), (None, false));
        assert!(svar.rapporter.len() == 2);
        let rot = p.mapp.rot();
        assert_eq!(std::fs::read(rot.join(r"Källa\b.txt")).unwrap(), b"ny b");
        // Mappen som blev tom försvinner också, men inget är raderat för gott.
        assert!(!rot.join(r"Källa\Åre").exists() && !p.finns(r"Mål\c.txt"));
        assert!(!rot.join(r"Källa\Tom").exists());
        let mut kvar: Vec<_> = (p.mapp.avbild().into_iter())
            .map(|fil| fil.0.display().to_string())
            .filter(|fil| {
                karna::filter::KORGNAMN
                    .iter()
                    .any(|korg| fil.contains(korg))
            })
            .map(|fil| fil.rsplit('\\').next().unwrap().to_owned())
            .filter(|namn| namn.ends_with(".txt") && namn.len() == 5)
            .collect();
        kvar.sort();
        assert_eq!(kvar, ["a.txt", "b.txt", "c.txt"]);
        let svar = p.kor();
        assert_eq!((svar.lika, svar.kopierade, svar.slangda), (2, 0, 0));
    }

    #[test]
    fn misslyckas_en_kopia_raderas_inget() {
        let p = Prov::ny(Riktning::BadaHall);
        let lager = &p.korare.app.lager;
        lager.tillat_kopiering(&p.par, true).unwrap();
        lager.tillat_papperskorg(&p.par, true).unwrap();
        (p.mapp)
            .skriv(r"Källa\a.txt", b"a", AR_2010)
            .skriv(r"Mål\b.txt", b"b", AR_2010);
        assert_eq!(p.kor().kopierade, 2);
        // Filen har flyttats i Mål, men den nya går inte att läsa.
        p.mapp.ta_bort(r"Mål\a.txt");
        p.mapp.skriv(r"Mål\ny.txt", b"a", AR_2010);
        let last = p.mapp.las_fast(r"Mål\ny.txt");
        let svar = p.kor();
        assert!(svar.titta && svar.slangda == 0 && svar.raderade == 1);
        assert!(p.finns(r"Källa\a.txt"));
        drop(last);
        let svar = p.kor();
        assert_eq!((svar.kopierade, svar.slangda), (1, 1));
        assert!(p.finns(r"Källa\ny.txt") && !p.finns(r"Källa\a.txt"));
    }

    #[test]
    fn manga_raderade_stoppar_tills_anvandaren_sager_ja() {
        let p = Prov::ny(Riktning::BadaHall);
        p.korare.app.lager.tillat_kopiering(&p.par, true).unwrap();
        for i in 0..210 {
            (p.mapp).skriv(&format!(r"Källa\{i}.jpg"), b"a", AR_2010 + i * 10);
        }
        p.mapp.skriv(r"Mål\annan.jpg", b"bb", AR_2010);
        assert_eq!(p.kor().kopierade, 211);
        // Lika många nya som raderade, som när fel disk är ansluten.
        for i in 0..205 {
            p.mapp.ta_bort(&format!(r"Mål\{i}.jpg"));
            (p.mapp).skriv(&format!(r"Mål\ny {i}.jpg"), b"ccc", AR_2025 + i * 10);
        }
        for _ in 0..2 {
            let svar = p.kor();
            let besked = svar.besked.unwrap().sv;
            assert!(svar.titta && besked.starts_with("205 filer har försvunnit från Mål"));
            assert_eq!((svar.kopierade, svar.sparrade), (0, 410));
            assert_eq!((svar.raderade, svar.okopierade), (205, 205));
        }
        let svar = p.kor_anda(Anda::Kopiera);
        assert_eq!(
            (svar.kopierade, svar.raderade, svar.okopierade),
            (410, 0, 0)
        );
        assert!(p.finns(r"Mål\0.jpg") && p.finns(r"Källa\ny 0.jpg"));
        assert!(schema::filer(&p.korare.app.lager, &p.id)[0]
            .grupper
            .is_empty());

        // Eller så ska raderingarna följa med.
        p.korare.app.lager.tillat_papperskorg(&p.par, true).unwrap();
        for i in 0..205 {
            p.mapp.ta_bort(&format!(r"Mål\{i}.jpg"));
        }
        let svar = p.kor();
        assert_eq!(
            (svar.slangda, svar.sparrade, svar.sparrade_raderade),
            (0, 205, 205)
        );
        let svar = p.kor_anda(Anda::Rensa);
        assert_eq!((svar.slangda, svar.sparrade, svar.titta), (205, 0, false));
        assert!(!p.finns(r"Källa\0.jpg") && p.finns(r"Källa\ny 0.jpg"));
    }

    #[test]
    fn forloppet_gar_att_lasa_medan_schemat_kors() {
        let p = Prov::ny(Riktning::TillMalet);
        p.korare.app.lager.tillat_kopiering(&p.par, true).unwrap();
        for i in 0..40 {
            (p.mapp).skriv(&format!(r"Källa\{i}.jpg"), b"a", AR_2010 + i * 10);
        }
        let klar = AtomicBool::new(false);
        let sedda = thread::scope(|trad| {
            let foljer = trad.spawn(|| {
                let mut sedda = Vec::new();
                while !klar.load(Relaxed) {
                    let lista = lista(&p.korare.app, false).unwrap();
                    if lista.scheman[0].kors {
                        sedda.extend(lista.forlopp);
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                sedda
            });
            {
                let _klar = Klar(&klar);
                assert_eq!(p.kor().kopierade, 40);
            }
            foljer.join().unwrap()
        });
        assert!(!sedda.is_empty() && sedda.iter().all(|f| f.id == p.id));
        let sist = sedda.last().unwrap();
        assert!(sist.steg != schema::Steg::Jamfor, "{sist:?}");
        let efter = lista(&p.korare.app, false).unwrap();
        assert!(!efter.scheman[0].kors && efter.forlopp.is_none());
    }

    #[test]
    fn en_pausad_korning_fortsatter_nar_anvandaren_vill() {
        let p = Prov::ny(Riktning::TillMalet);
        let lager = &p.korare.app.lager;
        lager.tillat_kopiering(&p.par, true).unwrap();
        for i in 0..200 {
            (p.mapp).skriv(&format!(r"Källa\{i}\a.jpg"), b"a", AR_2010 + i * 10);
            (p.mapp).skriv(&format!(r"Mål\{i}\a.jpg"), b"b", AR_2010 + i * 10);
        }
        p.mapp.skriv(r"Källa\ny.jpg", b"ny", AR_2010);
        let klar = AtomicBool::new(false);
        let korning = thread::scope(|trad| {
            trad.spawn(|| {
                while !klar.load(Relaxed) {
                    let _ = schema::stoppa(lager, Stopp::Pausa);
                    thread::sleep(Duration::from_millis(1));
                }
            });
            let _klar = Klar(&klar);
            p.korare.kor(&p.id, Anda::Nej).unwrap().unwrap()
        });
        assert!(
            korning.klar.is_none() && korning.pausad.is_some(),
            "{korning:?}"
        );
        assert!(!p.finns(r"Mål\ny.jpg") && korning.par[0].besked.is_none());
        let visad = &lista(&p.korare.app, false).unwrap().scheman[0];
        assert!(!visad.kors);
        let klar = p.korare.kor(&p.id, Anda::Nej).unwrap().unwrap();
        assert_eq!((&klar.id, klar.par[0].kopierade), (&korning.id, 1));
        assert!(p.finns(r"Mål\ny.jpg") && klar.pausad.is_none());
        assert_eq!(korningar::lista(lager).len(), 1);
    }

    #[test]
    fn pausen_sager_vad_som_ar_kvar() {
        let mut forlopp = Forlopp {
            steg: Steg::Kopierar,
            par: 1,
            antal_par: 1,
            filer: 1,
            alla_filer: 2,
            byte: 30,
            alla_byte: 100,
            ..Forlopp::default()
        };
        let mut par = [Parkorning {
            overifierade: 1,
            ..Parkorning::default()
        }];
        let kvar = |forlopp: &Forlopp, par: &[Parkorning]| {
            let paus = paus(forlopp, par, Anda::Nej);
            (paus.steg, paus.filer, paus.byte)
        };
        assert_eq!(kvar(&forlopp, &par), (Steg::Kopierar, 1, 70));
        // Allt är kopierat, men förloppet har inte hunnit med.
        par[0].overifierade = 2;
        assert_eq!(kvar(&forlopp, &par), (Steg::Verifierar, 2, 100));
        par[0].overifierade = 1;
        forlopp.filer = 2;
        assert_eq!(kvar(&forlopp, &par), (Steg::Verifierar, 2, 100));
    }

    #[test]
    fn samma_innehall_vantar_inte() {
        let p = Prov::ny(Riktning::BadaHall);
        let lager = &p.korare.app.lager;
        lager.tillat_kopiering(&p.par, true).unwrap();
        lager.tillat_papperskorg(&p.par, true).unwrap();
        for fil in ["a.txt", "b.txt"] {
            for sida in ["Källa", "Mål"] {
                p.mapp.skriv(&format!(r"{sida}\{fil}"), b"a", AR_2010);
            }
        }
        assert_eq!(p.kor().lika, 2);
        (p.mapp).skriv(r"Källa\a.txt", b"nytt", AR_2025).skriv(
            r"Mål\a.txt",
            b"nytt",
            AR_2025 + 100,
        );
        let svar = p.kor();
        assert_eq!((svar.lika, svar.vantar, svar.kopierade), (2, 0, 0));
        assert!(schema::filer(lager, &p.id)[0].grupper.is_empty());
        // Nästa gång vet schemat hur filen såg ut på båda sidor.
        p.mapp.skriv(r"Mål\a.txt", b"nyast", AR_2025 + 200);
        let svar = p.kor();
        assert_eq!((svar.kopierade, svar.ersatta, svar.vantar), (1, 1, 0));
        let andrad = p.mapp.rot().join(r"Källa\a.txt");
        assert_eq!(std::fs::read(andrad).unwrap(), b"nyast");
    }

    #[test]
    fn en_tom_mapp_stoppar_at_bada_hall() {
        let p = Prov::ny(Riktning::BadaHall);
        p.korare.app.lager.tillat_kopiering(&p.par, true).unwrap();
        p.mapp.skriv(r"Mål\a.jpg", b"a", AR_2010);
        let svar = p.kor();
        assert!(svar.titta && svar.besked.unwrap().sv.contains("tom"));
        assert_eq!((svar.sparrade, p.finns(r"Källa\a.jpg")), (1, false));
        assert_eq!(p.kor_anda(Anda::Rensa).sparrade, 1);
        assert_eq!(p.kor_anda(Anda::Kopiera).kopierade, 1);
        assert!(p.finns(r"Källa\a.jpg"));
    }
}
