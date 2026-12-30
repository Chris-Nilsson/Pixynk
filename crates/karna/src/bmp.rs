//! Bilden som avkodarna lämnar till fönstret. Samma för alla system.

/// Måtten som en bild ska avkodas med, innan den vrids. `None` om den är tom.
pub fn forminskad(b: u32, h: u32, vridning: u16, hojd: u32) -> Option<(u32, u32)> {
    if b == 0 || h == 0 || hojd == 0 {
        return None;
    }
    // Den vridna bilden ska rymmas i höjden, och ett panorama i bredden.
    let pa_sidan = (5..=8).contains(&vridning);
    let (vb, vh) = if pa_sidan { (h, b) } else { (b, h) };
    let skala = (f64::from(hojd) / f64::from(vh))
        .min(f64::from(hojd) * 3.0 / f64::from(vb))
        .min(1.0);
    let matt = |langd: u32| ((f64::from(langd) * skala).round() as u32).max(1);
    Some((matt(b), matt(h)))
}

/// En okomprimerad bild med 24 bitar per punkt och den översta raden först.
pub fn bmp(b: usize, h: usize, vridning: u16, punkter: &[u8]) -> Vec<u8> {
    let (bredd, hojd) = if (5..=8).contains(&vridning) {
        (h, b)
    } else {
        (b, h)
    };
    let rad = (bredd * 3).next_multiple_of(4);
    let mut ut = b"BM".to_vec();
    ut.extend(((54 + rad * hojd) as u32).to_le_bytes());
    ut.extend([0; 4]);
    ut.extend(54u32.to_le_bytes());
    ut.extend(40u32.to_le_bytes());
    ut.extend((bredd as u32).to_le_bytes());
    ut.extend((-(hojd as i32)).to_le_bytes());
    ut.extend([1, 0, 24, 0]);
    ut.extend([0; 24]);
    for y in 0..hojd {
        for x in 0..bredd {
            // Var punkten finns i bilden som inte är vriden.
            let (fran_x, fran_y) = match vridning {
                2 => (b - 1 - x, y),
                3 => (b - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (b - 1 - y, h - 1 - x),
                8 => (b - 1 - y, x),
                _ => (x, y),
            };
            let i = (fran_y * b + fran_x) * 3;
            ut.extend(&punkter[i..i + 3]);
        }
        ut.resize(54 + (y + 1) * rad, 0);
    }
    ut
}
