//! Mäter vad som skiljer mellan två versioner av samma bild. Räknar bara på
//! bildpunkter som redan är avkodade och omräknade till sRGB.
//!
//! Gränserna är provade på riktiga foton: en ny JPEG-sparning eller en annan
//! färgprofil ska inte ge några utpekade ställen.

/// Bildpunkterna i en rättvänd bild, tre byte per punkt: rött, grönt, blått.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bildyta {
    pub bredd: usize,
    pub hojd: usize,
    pub punkter: Vec<u8>,
}

/// Hur bilderna passar ihop. A är den första bilden och B den andra.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Samma,
    /// Samma motiv i två storlekar.
    Storlek,
    /// B är A vriden så här många grader medurs.
    Vriden(u16),
    Spegelvand,
    /// B är en del av A, eller tvärtom. `andel` av ytan är kvar.
    Beskuren {
        a_ar_mindre: bool,
        andel: f64,
    },
    /// Motiven gick inte att passa ihop.
    Okand,
}

/// Tal över noll betyder att A har mer: ljusare, varmare och så vidare.
/// Kvoter är A delat med B.
#[derive(Clone, Debug, PartialEq)]
pub struct Utseende {
    /// Hur stor del av bildpunkterna som skiljer så att det kan synas.
    pub andel: f64,
    pub svartvit: [bool; 2],
    /// Exponeringssteg för hela bilden, de mörka och de ljusa partierna.
    pub ljus: f64,
    pub skuggor: f64,
    pub hogdagrar: f64,
    /// Steg i hörnen jämfört med mitten.
    pub kanter: f64,
    pub kontrast: f64,
    pub farg: f64,
    /// Saknas om bilden inte har några neutrala ytor att mäta på.
    pub varme: Option<f64>,
    pub detaljer: f64,
    pub stallen: Stallen,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stallen {
    /// Enskilda ställen som skiljer mer än resten av bilden.
    Fa(Vec<Stalle>),
    /// Så mycket är ändrat att det inte går att peka ut något.
    Manga,
}

/// Mitten och radien, som delar av bildens bredd och höjd. Radien är en del av
/// bredden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stalle {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    /// Om det finns tydligt fler detaljer där i den ena bilden.
    pub mest_i_a: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Analys {
    pub form: Form,
    /// Saknas när bildpunkterna inte går att jämföra var för sig.
    pub utseende: Option<Utseende>,
}

/// Rutans sida i bildpunkter.
const RUTA: usize = 32;
const LITEN: usize = 16;
/// Så många ställen pekas ut som mest.
const MAX_STALLEN: usize = 12;

pub fn analysera(a: &Bildyta, b: &Bildyta) -> Analys {
    let form = form(a, b);
    let utseende = match form {
        Form::Samma => utseende(a, b),
        Form::Storlek => {
            let (bredd, hojd) = (a.bredd.min(b.bredd), a.hojd.min(b.hojd));
            utseende(&a.forminskad(bredd, hojd), &b.forminskad(bredd, hojd))
        }
        _ => None,
    };
    Analys { form, utseende }
}

impl Bildyta {
    /// Medelvärdet av punkterna som varje ny punkt täcker.
    fn forminskad(&self, bredd: usize, hojd: usize) -> Self {
        if (bredd, hojd) == (self.bredd, self.hojd) {
            return self.clone();
        }
        let mut punkter = Vec::with_capacity(bredd * hojd * 3);
        for y in 0..hojd {
            let (y0, y1) = granser(y, hojd, self.hojd);
            for x in 0..bredd {
                let (x0, x1) = granser(x, bredd, self.bredd);
                let mut summa = [0u32; 3];
                for rad in y0..y1 {
                    let start = rad * self.bredd;
                    for punkt in self.punkter[(start + x0) * 3..(start + x1) * 3]
                        .as_chunks::<3>()
                        .0
                        .iter()
                    {
                        for (s, v) in summa.iter_mut().zip(punkt) {
                            *s += u32::from(*v);
                        }
                    }
                }
                let antal = ((y1 - y0) * (x1 - x0)) as u32;
                punkter.extend(summa.map(|s| ((s + antal / 2) / antal) as u8));
            }
        }
        Self {
            bredd,
            hojd,
            punkter,
        }
    }

    fn ljushet(&self) -> Vec<u8> {
        self.punkter
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| ljushet(p[0], p[1], p[2]))
            .collect()
    }
}

fn granser(i: usize, ny: usize, gammal: usize) -> (usize, usize) {
    let fran = i * gammal / ny;
    (fran, ((i + 1) * gammal / ny).max(fran + 1))
}

fn ljushet(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 + 500) / 1000) as u8
}

/// Gråskala med få punkter, för att passa ihop bilderna.
struct Skiss {
    b: usize,
    h: usize,
    v: Vec<f64>,
}

impl Skiss {
    fn ny(yta: &Bildyta, b: usize, h: usize) -> Self {
        let (b, h) = (b.max(1), h.max(1));
        let v = yta.forminskad(b, h).ljushet();
        Self {
            b,
            h,
            v: v.into_iter().map(f64::from).collect(),
        }
    }

    fn flyttad(&self, b: usize, h: usize, fran: impl Fn(usize, usize) -> (usize, usize)) -> Self {
        let v = (0..h)
            .flat_map(|y| (0..b).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (x, y) = fran(x, y);
                self.v[y * self.b + x]
            })
            .collect();
        Self { b, h, v }
    }
}

/// Hur väl två lika långa serier följer varandra: 1 är helt lika.
fn likhet(a: impl Iterator<Item = f64> + Clone, b: impl Iterator<Item = f64> + Clone) -> f64 {
    let (mut n, mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (x, y) in a.zip(b) {
        n += 1.0;
        sa += x;
        sb += y;
        saa += x * x;
        sbb += y * y;
        sab += x * y;
    }
    let (va, vb) = (saa - sa * sa / n, sbb - sb * sb / n);
    if va <= n || vb <= n {
        // Nästan enfärgade bilder går inte att känna igen på mönstret.
        return if va <= n && vb <= n { 1.0 } else { 0.0 };
    }
    (sab - sa * sb / n) / (va * vb).sqrt()
}

/// Så lika måste motiven vara för att räknas som samma.
const SAMMA_MOTIV: f64 = 0.85;

fn form(a: &Bildyta, b: &Bildyta) -> Form {
    if a.bredd < 8 || a.hojd < 8 || b.bredd < 8 || b.hojd < 8 {
        return Form::Okand;
    }
    let samma_matt = (a.bredd, a.hojd) == (b.bredd, b.hojd);
    let sidkvot = |y: &Bildyta| y.bredd as f64 / y.hojd as f64;
    let skalad = 160.0 / a.bredd.max(a.hojd) as f64;
    let matt = |l: usize| ((l as f64 * skalad).round() as usize).max(1);
    let (sb, sh) = (matt(a.bredd), matt(a.hojd));
    let sa = Skiss::ny(a, sb, sh);
    let lika = |x: &Skiss| likhet(sa.v.iter().copied(), x.v.iter().copied());

    let (kvot_a, kvot_b) = (sidkvot(a), sidkvot(b));
    if (kvot_a / kvot_b - 1.0).abs() < 0.01 {
        let rak = Skiss::ny(b, sb, sh);
        let val = [
            (Form::Samma, lika(&rak)),
            (
                Form::Vriden(180),
                lika(&rak.flyttad(sb, sh, |x, y| (sb - 1 - x, sh - 1 - y))),
            ),
            (
                Form::Spegelvand,
                lika(&rak.flyttad(sb, sh, |x, y| (sb - 1 - x, y))),
            ),
        ];
        if val[0].1 >= SAMMA_MOTIV {
            return if samma_matt {
                Form::Samma
            } else {
                Form::Storlek
            };
        }
        if let Some((form, _)) = bast(&val[1..]) {
            return form;
        }
    }
    if (kvot_a * kvot_b - 1.0).abs() < 0.01 {
        // B är A vriden ett kvarts varv.
        let liggande = Skiss::ny(b, sh, sb);
        let val = [
            (
                Form::Vriden(90),
                lika(&liggande.flyttad(sb, sh, |x, y| (sh - 1 - y, x))),
            ),
            (
                Form::Vriden(270),
                lika(&liggande.flyttad(sb, sh, |x, y| (y, sb - 1 - x))),
            ),
        ];
        if let Some((form, _)) = bast(&val) {
            return form;
        }
    }
    beskarning(a, b).unwrap_or(Form::Okand)
}

fn bast(val: &[(Form, f64)]) -> Option<(Form, f64)> {
    val.iter()
        .copied()
        .filter(|(_, likhet)| *likhet >= SAMMA_MOTIV)
        .max_by(|x, y| x.1.total_cmp(&y.1))
}

/// Letar efter den mindre bilden i den större, med samma storlek på motivet.
fn beskarning(a: &Bildyta, b: &Bildyta) -> Option<Form> {
    let a_ar_mindre = a.bredd <= b.bredd && a.hojd <= b.hojd;
    let b_ar_mindre = b.bredd <= a.bredd && b.hojd <= a.hojd;
    if a_ar_mindre == b_ar_mindre {
        return None;
    }
    let (stor, liten) = if a_ar_mindre { (b, a) } else { (a, b) };
    let andel = |x: &Bildyta| (x.bredd * x.hojd) as f64;
    let andel = andel(liten) / andel(stor);
    // En mycket liten del går inte att känna igen säkert.
    if andel < 0.1 {
        return None;
    }
    let steg = stor.bredd.max(stor.hojd).div_ceil(160).max(1);
    let stor = Skiss::ny(stor, stor.bredd / steg, stor.hojd / steg);
    let liten = Skiss::ny(liten, liten.bredd / steg, liten.hojd / steg);
    if liten.b > stor.b || liten.h > stor.h {
        return None;
    }
    let mut mest = 0.0f64;
    for dy in 0..=stor.h - liten.h {
        for dx in 0..=stor.b - liten.b {
            let del = (0..liten.h).flat_map(|y| {
                let start = (y + dy) * stor.b + dx;
                stor.v[start..start + liten.b].iter().copied()
            });
            mest = mest.max(likhet(del, liten.v.iter().copied()));
        }
    }
    (mest >= 0.9).then_some(Form::Beskuren { a_ar_mindre, andel })
}

/// En ruta i båda bilderna.
#[derive(Clone, Copy, Default)]
struct Ruta {
    /// Ljushetens medelvärde i A och B.
    l: [f64; 2],
    varians: [f64; 2],
    /// Hur väl mönstret i rutan stämmer.
    likhet: f64,
    /// Skillnaden i ljushet, som mest i någon av rutans fyra delar.
    skiljer: f64,
    rgb: [[f64; 3]; 2],
}

fn utseende(a: &Bildyta, b: &Bildyta) -> Option<Utseende> {
    let (bredd, hojd) = (a.bredd, a.hojd);
    let (rb, rh) = (bredd / RUTA, hojd / RUTA);
    if rb < 4 || rh < 4 {
        return None;
    }
    let (la, lb) = (a.ljushet(), b.ljushet());
    let rutor: Vec<Ruta> = (0..rb * rh)
        .map(|i| ruta(a, b, &la, &lb, i % rb * RUTA, i / rb * RUTA))
        .collect();
    let synliga = a
        .punkter
        .as_chunks::<3>()
        .0
        .iter()
        .zip(b.punkter.as_chunks::<3>().0.iter())
        .filter(|(p, q)| p.iter().zip(*q).any(|(x, y)| x.abs_diff(*y) > 8))
        .count();

    // Ljusheten är lagrad ungefär som roten ur ljuset, därav 2,2.
    let steg = |x: f64, y: f64| 2.2 * ((x + 2.0) / (y + 2.0)).log2();
    let ljusare = |rutor: &mut dyn Iterator<Item = &Ruta>| {
        median(rutor.map(|r| steg(r.l[0], r.l[1])).collect()).unwrap_or(0.0)
    };
    let mut ordnade: Vec<&Ruta> = rutor.iter().collect();
    ordnade.sort_by(|x, y| (x.l[0] + x.l[1]).total_cmp(&(y.l[0] + y.l[1])));
    let sjattedel = (ordnade.len() / 6).max(1);

    let kulor = [0, 1].map(|i| medel(rutor.iter().map(|r| kulorthet(r.rgb[i]))));
    // En bild räknas som svartvit om inte ens rutorna har någon färg.
    let svartvit = kulor.map(|k| k < 1.5);
    let spridning = [0, 1].map(|i| {
        let mitt = medel(rutor.iter().map(|r| r.l[i]));
        medel(rutor.iter().map(|r| (r.l[i] - mitt).powi(2))).sqrt()
    });
    let kvot = |v: [f64; 2]| if v[1] > 0.5 { v[0] / v[1] } else { 1.0 };
    let ljus = ljusare(&mut rutor.iter());
    // Ett annat ljus ändrar också spridningen och färgerna, i samma grad.
    let av_ljuset = (ljus / 2.2).exp2();
    let kontrast = kvot(spridning) / av_ljuset;
    let farg = if svartvit[0] || svartvit[1] {
        1.0
    } else {
        kvot(kulor) / av_ljuset
    };
    Some(Utseende {
        andel: synliga as f64 / (bredd * hojd) as f64,
        svartvit,
        ljus,
        skuggor: ljusare(&mut ordnade.iter().take(sjattedel).copied()),
        hogdagrar: ljusare(&mut ordnade.iter().rev().take(sjattedel).copied()),
        kanter: kanter(&rutor, rb, rh),
        kontrast,
        farg,
        varme: if svartvit[0] || svartvit[1] {
            None
        } else {
            varme(&rutor, farg)
        },
        detaljer: detaljer(&la, &lb, bredd, hojd),
        stallen: stallen(&rutor, rb, rh, bredd, hojd),
    })
}

fn ruta(a: &Bildyta, b: &Bildyta, la: &[u8], lb: &[u8], x0: usize, y0: usize) -> Ruta {
    let bredd = a.bredd;
    let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut delar = [0u64; 4];
    let mut rgb = [[0u64; 3]; 2];
    for y in 0..RUTA {
        let start = (y0 + y) * bredd + x0;
        for x in 0..RUTA {
            let i = start + x;
            let (p, q) = (u64::from(la[i]), u64::from(lb[i]));
            sa += p;
            sb += q;
            saa += p * p;
            sbb += q * q;
            sab += p * q;
            delar[y / LITEN * 2 + x / LITEN] += p.abs_diff(q);
            for (summa, yta) in rgb.iter_mut().zip([a, b]) {
                for (s, v) in summa.iter_mut().zip(&yta.punkter[i * 3..i * 3 + 3]) {
                    *s += u64::from(*v);
                }
            }
        }
    }
    let n = (RUTA * RUTA) as f64;
    let [ma, mb] = [sa, sb].map(|s| s as f64 / n);
    let varians = [saa as f64 / n - ma * ma, sbb as f64 / n - mb * mb];
    let samband = sab as f64 / n - ma * mb;
    Ruta {
        l: [ma, mb],
        varians,
        likhet: samband / (varians[0] * varians[1]).sqrt().max(1.0),
        skiljer: delar.into_iter().max().unwrap_or(0) as f64 / (LITEN * LITEN) as f64,
        rgb: rgb.map(|summa| summa.map(|s| s as f64 / n)),
    }
}

fn medel(varden: impl Iterator<Item = f64>) -> f64 {
    let (n, summa) = varden.fold((0.0, 0.0), |(n, s), v| (n + 1.0, s + v));
    if n > 0.0 {
        summa / n
    } else {
        0.0
    }
}

fn median(mut varden: Vec<f64>) -> Option<f64> {
    varden.sort_by(f64::total_cmp);
    varden.get(varden.len() / 2).copied()
}

/// Skillnaden mellan den starkaste och den svagaste färgen.
fn kulorthet(rgb: [f64; 3]) -> f64 {
    let [r, g, b] = rgb;
    r.max(g).max(b) - r.min(g).min(b)
}

/// Hur mycket ljusare hörnen är än mitten i A, när hänsyn är tagen till att
/// mörka och ljusa partier kan ha ändrats olika i hela bilden.
fn kanter(rutor: &[Ruta], rb: usize, rh: usize) -> f64 {
    const TRAPPSTEG: usize = 32;
    let trappa = |r: &Ruta| (r.l[1] as usize * TRAPPSTEG / 256).min(TRAPPSTEG - 1);
    let steg = |r: &Ruta| 2.2 * ((r.l[0] + 2.0) / (r.l[1] + 2.0)).log2();
    let avstand = |i: usize| {
        let mitt = |i: usize, antal: usize| (i as f64 + 0.5) / antal as f64 * 2.0 - 1.0;
        let (x, y) = (mitt(i % rb, rb), mitt(i / rb, rh));
        ((x * x + y * y) / 2.0).sqrt()
    };
    // Bara ljusnivåer som finns både i mitten och i hörnen går att jämföra.
    let mut skillnader = Vec::new();
    // I nästan svarta ytor blir små fel stora.
    for niva in 3..TRAPPSTEG {
        let del = |innanfor: &dyn Fn(f64) -> bool| -> Vec<f64> {
            rutor
                .iter()
                .enumerate()
                .filter(|(i, r)| trappa(r) == niva && innanfor(avstand(*i)))
                .map(|(_, r)| steg(r))
                .collect()
        };
        let (mitten, horn) = (del(&|r| r < 0.4), del(&|r| r > 0.8));
        let vikt = mitten.len().min(horn.len());
        if vikt < 8 {
            continue;
        }
        if let (Some(m), Some(h)) = (median(mitten), median(horn)) {
            skillnader.push((h - m, vikt as f64));
        }
    }
    let vikt: f64 = skillnader.iter().map(|(_, v)| v).sum();
    if vikt < 24.0 {
        return 0.0;
    }
    skillnader.iter().map(|(d, v)| d * v).sum::<f64>() / vikt
}

/// Mäts på ytor som är nästan grå i båda bilderna, så att starkare färger inte
/// tas för en annan ton. Svaret är i procent av ljusheten.
fn varme(rutor: &[Ruta], farg: f64) -> Option<f64> {
    let neutrala: Vec<f64> = rutor
        .iter()
        .filter(|r| r.rgb.iter().all(|rgb| kulorthet(*rgb) < 40.0) && r.l.iter().all(|l| *l > 25.0))
        .map(|r| {
            let varm = |i: usize| (r.rgb[i][0] - r.rgb[i][2]) / r.l[i];
            (varm(0) - farg * varm(1)) * 100.0
        })
        .collect();
    if neutrala.len() * 20 < rutor.len() || neutrala.len() < 12 {
        return None;
    }
    median(neutrala)
}

/// Kvoten mellan de finaste detaljerna, när den vanliga kontrasten är borträknad.
fn detaljer(la: &[u8], lb: &[u8], bredd: usize, hojd: usize) -> f64 {
    // Hur mycket en punkt avviker från grannarna på ett visst avstånd.
    let styrka = |l: &[u8], avstand: usize| -> f64 {
        let mut summa = 0u64;
        for y in (avstand..hojd - avstand).step_by(2) {
            for x in (avstand + y % 2..bredd - avstand).step_by(2) {
                let i = y * bredd + x;
                let v = |i: usize| i32::from(l[i]);
                let grannar = v(i - avstand)
                    + v(i + avstand)
                    + v(i - avstand * bredd)
                    + v(i + avstand * bredd);
                summa += (4 * v(i) - grannar).unsigned_abs() as u64;
            }
        }
        summa as f64
    };
    let kvot = |avstand: usize| {
        let (a, b) = (styrka(la, avstand), styrka(lb, avstand));
        if a > 0.0 && b > 0.0 {
            a / b
        } else {
            1.0
        }
    };
    kvot(1) / kvot(12)
}

fn stallen(rutor: &[Ruta], rb: usize, rh: usize, bredd: usize, hojd: usize) -> Stallen {
    let vanligt = median(rutor.iter().map(|r| r.skiljer).collect()).unwrap_or(0.0);
    let traff = |(i, r): (usize, &Ruta)| {
        let monster = r.varians[0].max(r.varians[1]) > 25.0;
        // En ändring av hela bilden, eller av ena kanten, är inget ställe.
        let sticker_ut = || {
            let (x, y) = (i % rb, i / rb);
            let runt = (y.saturating_sub(3)..(y + 4).min(rh))
                .flat_map(|y| (x.saturating_sub(3)..(x + 4).min(rb)).map(move |x| y * rb + x))
                .map(|n| rutor[n].skiljer);
            r.skiljer > 3.0 * median(runt.collect()).unwrap_or(0.0) + 12.0
        };
        (r.skiljer > 3.0 * vanligt + 12.0 && sticker_ut()) || (monster && r.likhet < 0.6)
    };
    let mut kvar: Vec<bool> = rutor.iter().enumerate().map(traff).collect();
    let antal = kvar.iter().filter(|t| **t).count();
    if antal * 25 > rutor.len() {
        return Stallen::Manga;
    }
    let mut stallen = Vec::new();
    for i in 0..kvar.len() {
        if !kvar[i] {
            continue;
        }
        // Rutor nära varandra är samma ställe.
        let mut grupp = Vec::new();
        let mut ko = vec![i];
        kvar[i] = false;
        while let Some(i) = ko.pop() {
            grupp.push(i);
            let (x, y) = (i % rb, i / rb);
            for ny in (y.saturating_sub(2)..(y + 3).min(rh))
                .flat_map(|y| (x.saturating_sub(2)..(x + 3).min(rb)).map(move |x| y * rb + x))
            {
                if std::mem::take(&mut kvar[ny]) {
                    ko.push(ny);
                }
            }
        }
        stallen.push(stalle(&grupp, rutor, rb, bredd, hojd));
    }
    if stallen.len() > MAX_STALLEN {
        return Stallen::Manga;
    }
    Stallen::Fa(stallen)
}

fn stalle(grupp: &[usize], rutor: &[Ruta], rb: usize, bredd: usize, hojd: usize) -> Stalle {
    let grans = |v: &dyn Fn(usize) -> usize| {
        let varden = grupp.iter().map(|&i| v(i));
        let (min, max) = varden.fold((usize::MAX, 0), |(l, h), v| (l.min(v), h.max(v)));
        ((min * RUTA) as f64, ((max + 1) * RUTA) as f64)
    };
    let ((x0, x1), (y0, y1)) = (grans(&|i| i % rb), grans(&|i| i / rb));
    let varians = [0, 1].map(|s| medel(grupp.iter().map(|&i| rutor[i].varians[s])));
    let mest_i_a = if varians[0] > 2.0 * varians[1] + 10.0 {
        Some(true)
    } else if varians[1] > 2.0 * varians[0] + 10.0 {
        Some(false)
    } else {
        None
    };
    Stalle {
        x: (x0 + x1) / 2.0 / bredd as f64,
        y: (y0 + y1) / 2.0 / hojd as f64,
        r: (x1 - x0).hypot(y1 - y0) / 2.0 / bredd as f64,
        mest_i_a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: usize = 640;
    const H: usize = 480;

    /// Ett påhittat motiv med ytor, mönster och färg.
    fn motiv(b: usize, h: usize, farg: impl Fn(f64, f64, [f64; 3]) -> [f64; 3]) -> Bildyta {
        let mut punkter = Vec::new();
        for y in 0..h {
            for x in 0..b {
                let (u, v) = (x as f64 / b as f64, y as f64 / h as f64);
                let yta = 60.0 + 110.0 * v + 30.0 * (u * 9.0).sin() * (v * 7.0 + u * 3.0).cos();
                let monster = if v > 0.4 {
                    22.0 * (u * 150.0).sin() * (v * 110.0 + u * 40.0).cos()
                } else {
                    0.0
                };
                let l = yta + monster;
                let kulor = 26.0 * (u * 5.0 + v * 2.0).sin().max(0.0);
                let punkt = farg(u, v, [l + kulor, l, l - kulor * 0.6]);
                punkter.extend(punkt.map(|v| v.round().clamp(0.0, 255.0) as u8));
            }
        }
        Bildyta {
            bredd: b,
            hojd: h,
            punkter,
        }
    }

    fn vanlig() -> Bildyta {
        motiv(B, H, |_, _, p| p)
    }

    fn mat(a: &Bildyta) -> Utseende {
        let analys = analysera(a, &vanlig());
        assert_eq!(analys.form, Form::Samma);
        analys.utseende.unwrap()
    }

    #[test]
    fn lika_bilder_skiljer_inte() {
        let u = mat(&vanlig());
        assert_eq!((u.andel, u.ljus, u.kanter), (0.0, 0.0, 0.0));
        assert_eq!(u.stallen, Stallen::Fa(Vec::new()));
        assert_eq!((u.kontrast, u.farg, u.detaljer), (1.0, 1.0, 1.0));
    }

    #[test]
    fn ljus_och_farg_mats_var_for_sig() {
        // Ett halvt steg mer ljus.
        let u = mat(&motiv(B, H, |_, _, p| {
            p.map(|v| v * 0.5f64.exp2().powf(1.0 / 2.2))
        }));
        assert!((u.ljus - 0.5).abs() < 0.06, "{u:?}");
        assert!(
            (u.farg - 1.0).abs() < 0.05 && (u.kontrast - 1.0).abs() < 0.06,
            "{u:?}"
        );

        let u = mat(&motiv(B, H, |_, _, p| {
            let l = (p[0] + p[1] + p[2]) / 3.0;
            p.map(|v| l + (v - l) * 1.4)
        }));
        assert!(u.farg > 1.25 && u.ljus.abs() < 0.1, "{u:?}");
        assert_eq!(u.stallen, Stallen::Fa(Vec::new()));

        let u = mat(&motiv(B, H, |_, _, p| [(p[0] + p[1] + p[2]) / 3.0; 3]));
        assert_eq!(u.svartvit, [true, false]);

        let u = mat(&motiv(B, H, |_, _, p| [p[0] * 1.06, p[1], p[2] * 0.92]));
        assert!(u.varme.unwrap() > 6.0, "{u:?}");
    }

    #[test]
    fn ljusare_kanter_ar_inget_stalle() {
        // Ljusheten går från vänster till höger, så att den är blandad överallt.
        let stor = |kant: f64| {
            motiv(1600, 1200, |u, v, _| {
                let r = ((u * 2.0 - 1.0).powi(2) + (v * 2.0 - 1.0).powi(2)) / 2.0;
                let l = 120.0 + 50.0 * (u * 31.0).sin() * (v * 23.0).cos();
                [l * (1.0 + kant * r * r); 3]
            })
        };
        let u = analysera(&stor(0.3), &stor(0.0)).utseende.unwrap();
        assert!(u.kanter > 0.2, "{u:?}");
        assert_eq!(u.stallen, Stallen::Fa(Vec::new()));
    }

    #[test]
    fn en_flack_pekas_ut() {
        let flack = |u: f64, v: f64| (u * B as f64 - 200.0).hypot(v * H as f64 - 90.0) < 9.0;
        // Fläcken syns även när hela bilden är svartvit och ljusare.
        for svartvit in [false, true] {
            let u = mat(&motiv(B, H, |u, v, p| {
                let p = if svartvit { [p[1] * 1.2; 3] } else { p };
                if flack(u, v) {
                    [15.0; 3]
                } else {
                    p
                }
            }));
            let Stallen::Fa(stallen) = &u.stallen else {
                panic!("{u:?}");
            };
            let [s] = stallen[..] else {
                panic!("{stallen:?}");
            };
            let avstand = ((s.x * B as f64) - 200.0).hypot((s.y * H as f64) - 90.0);
            assert!(avstand < s.r * B as f64, "{s:?}");
            assert_eq!(s.mest_i_a, Some(true));
        }
    }

    #[test]
    fn formen_kanns_igen() {
        let b = vanlig();
        let vand = |bredd: usize, hojd: usize, fran: &dyn Fn(usize, usize) -> (usize, usize)| {
            let punkter = (0..bredd * hojd)
                .flat_map(|i| {
                    let (x, y) = fran(i % bredd, i / bredd);
                    let i = (y * B + x) * 3;
                    b.punkter[i..i + 3].to_vec()
                })
                .collect();
            Bildyta {
                bredd,
                hojd,
                punkter,
            }
        };
        let form = |x: &Bildyta| analysera(&b, x).form;
        assert_eq!(form(&vand(H, B, &|x, y| (y, H - 1 - x))), Form::Vriden(90));
        assert_eq!(form(&vand(H, B, &|x, y| (B - 1 - y, x))), Form::Vriden(270));
        assert_eq!(
            form(&vand(B, H, &|x, y| (B - 1 - x, H - 1 - y))),
            Form::Vriden(180)
        );
        assert_eq!(form(&vand(B, H, &|x, y| (B - 1 - x, y))), Form::Spegelvand);
        let liten = b.forminskad(B / 2, H / 2);
        let analys = analysera(&b, &liten);
        assert_eq!(analys.form, Form::Storlek);
        assert_eq!(analys.utseende.unwrap().stallen, Stallen::Fa(Vec::new()));
        let del = vand(480, 400, &|x, y| (x + 100, y + 50));
        let andel = 480.0 * 400.0 / (640.0 * 480.0);
        assert_eq!(
            form(&del),
            Form::Beskuren {
                a_ar_mindre: false,
                andel
            }
        );
        let annan = motiv(B, H, |u, v, _| [255.0 * u * (1.0 - v); 3]);
        assert_eq!(form(&annan), Form::Okand);
        assert_eq!(analysera(&b, &annan).utseende, None);
    }

    #[test]
    fn mycket_sma_och_enfargade_bilder_gar_bra() {
        for (b, h) in [(1, 1), (7, 9), (40, 40), (3000, 2)] {
            let bild = motiv(b, h, |_, _, _| [128.0; 3]);
            analysera(&bild, &bild);
            analysera(&bild, &vanlig());
            analysera(&vanlig(), &bild);
        }
        let gra = motiv(B, H, |_, _, _| [128.0; 3]);
        assert_eq!(analysera(&gra, &gra).utseende.unwrap().andel, 0.0);
    }
}
