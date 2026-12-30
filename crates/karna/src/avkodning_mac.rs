//! Avkodar bilder och film med det som ingår i macOS: ImageIO och
//! AVFoundation. Motsvarar `avkodning.rs`.
//!
//! ImageIO får aldrig filens sökväg, bara en funktion som läser ur den öppna
//! filen. AVFoundation kräver sökvägen, men läser bara. Resultatet är en BMP i
//! minnet, i färgrymden sRGB.

#![allow(unsafe_code)]

use std::ffi::{c_void, CStr};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::ptr::null;

use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::msg_send;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyClass, AnyObject};

use crate::bmp::{bmp, forminskad};
use crate::system::{fil_url, sokvag_till, Agd, Cf};

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    b: f64,
    h: f64,
}

type HamtaByte = extern "C" fn(*mut c_void, *mut c_void, i64, usize) -> usize;

/// Samma uppbyggnad som CGDataProviderDirectCallbacks.
#[repr(C)]
struct Lasning {
    version: u32,
    pekare: *const c_void,
    slapp_pekare: *const c_void,
    hamta: HamtaByte,
    slapp: extern "C" fn(*mut c_void),
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    static kCGColorSpaceSRGB: Cf;
    fn CGDataProviderCreateDirect(info: *mut c_void, langd: i64, lasning: *const Lasning) -> Cf;
    fn CGColorSpaceCreateWithName(namn: Cf) -> Cf;
    fn CGBitmapContextCreate(
        data: *mut c_void,
        b: usize,
        h: usize,
        bitar: usize,
        rad: usize,
        rymd: Cf,
        form: u32,
    ) -> Cf;
    fn CGContextSetInterpolationQuality(yta: Cf, kvalitet: i32);
    fn CGContextSetRGBFillColor(yta: Cf, r: f64, g: f64, b: f64, a: f64);
    fn CGContextFillRect(yta: Cf, del: CGRect);
    fn CGContextDrawImage(yta: Cf, del: CGRect, bild: Cf);
    fn CGImageGetWidth(bild: Cf) -> usize;
    fn CGImageGetHeight(bild: Cf) -> usize;
}

#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    static kCGImagePropertyOrientation: Cf;
    fn CGImageSourceCreateWithDataProvider(data: Cf, val: Cf) -> Cf;
    fn CGImageSourceGetPrimaryImageIndex(kalla: Cf) -> usize;
    fn CGImageSourceCreateImageAtIndex(kalla: Cf, nummer: usize, val: Cf) -> Cf;
    fn CGImageSourceCopyPropertiesAtIndex(kalla: Cf, nummer: usize, val: Cf) -> Cf;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFDictionaryGetValue(lista: Cf, nyckel: Cf) -> Cf;
    fn CFNumberGetValue(tal: Cf, typ: isize, ut: *mut c_void) -> u8;
}

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    // Används inte, men gör att AVFoundation säkert följer med.
    static AVURLAssetPreferPreciseDurationAndTimingKey: Cf;
}

/// Bilden i en TIFF, HEIC eller annan fil som macOS kan avkoda.
pub fn bild(fil: File, hojd: u32) -> Option<Vec<u8>> {
    // SAFETY: alla objekt ägs av `Agd` och lever tills funktionen är klar.
    autoreleasepool(|_| unsafe {
        let data = data(fil)?;
        let kalla = Agd::ny(CGImageSourceCreateWithDataProvider(data.0, null()))?;
        let nummer = CGImageSourceGetPrimaryImageIndex(kalla.0);
        let bild = Agd::ny(CGImageSourceCreateImageAtIndex(kalla.0, nummer, null()))?;
        rita(&bild, vridning(&kalla, nummer), hojd)
    })
}

/// En ruta från början av en film.
pub fn film(fil: File, hojd: u32) -> Option<Vec<u8>> {
    let url = fil_url(&sokvag_till(&fil)?)?;
    // SAFETY: klasserna och metoderna finns i AVFoundation, med de här typerna.
    autoreleasepool(|_| unsafe {
        if AVURLAssetPreferPreciseDurationAndTimingKey.is_null() {
            return None;
        }
        let klass = |namn: &CStr| AnyClass::get(namn);
        let val: Option<&AnyObject> = None;
        let film: Option<Retained<AnyObject>> =
            msg_send![klass(c"AVURLAsset")?, URLAssetWithURL: &*url, options: val];
        let film = film?;
        let rutor: Option<Retained<AnyObject>> =
            msg_send![klass(c"AVAssetImageGenerator")?, assetImageGeneratorWithAsset: &*film];
        let rutor = rutor?;
        // Vrider rutan som filmen ska visas.
        let _: () = msg_send![&rutor, setAppliesPreferredTrackTransform: true];
        // Den allra första rutan är ofta svart.
        let langd: CMTime = msg_send![&film, duration];
        [langd.sekunder().min(2.0) / 2.0, 0.0]
            .into_iter()
            .find_map(|sekund| {
                let ruta: *mut CGImage = msg_send![
                    &rutor,
                    copyCGImageAtTime: CMTime::vid(sekund),
                    actualTime: null::<CMTime>().cast_mut(),
                    error: null::<*mut AnyObject>().cast_mut()
                ];
                rita(&Agd::ny(ruta.cast_const().cast())?, 1, hojd)
            })
    })
}

#[repr(C)]
struct CGImage([u8; 0]);

// SAFETY: så här beskriver Objective-C en CGImageRef.
unsafe impl RefEncode for CGImage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
}

/// En tidpunkt i en film.
#[repr(C)]
#[derive(Clone, Copy)]
struct CMTime {
    varde: i64,
    per_sekund: i32,
    lage: u32,
    epok: i64,
}

// SAFETY: samma uppbyggnad som i CoreMedia.
unsafe impl Encode for CMTime {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING],
    );
}

// SAFETY: en vanlig pekare till strukturen ovan.
unsafe impl RefEncode for CMTime {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

impl CMTime {
    fn vid(sekund: f64) -> Self {
        Self {
            varde: (sekund * 600.0) as i64,
            per_sekund: 600,
            lage: 1,
            epok: 0,
        }
    }

    /// Noll om längden är okänd eller oändlig.
    fn sekunder(self) -> f64 {
        if self.lage != 1 || self.per_sekund <= 0 {
            return 0.0;
        }
        (self.varde as f64 / f64::from(self.per_sekund)).max(0.0)
    }
}

/// Filen som en källa för macOS. Den kan bara läsas.
fn data(fil: File) -> Option<Agd> {
    extern "C" fn hamta(fil: *mut c_void, till: *mut c_void, plats: i64, antal: usize) -> usize {
        let Ok(plats) = u64::try_from(plats) else {
            return 0;
        };
        // SAFETY: `fil` kommer från `Box::into_raw` nedan, och den som anropar
        // lovar att bufferten rymmer `antal` byte.
        let (fil, ut) = unsafe {
            (
                &*fil.cast::<File>(),
                std::slice::from_raw_parts_mut(till.cast::<u8>(), antal),
            )
        };
        let mut klart = 0;
        while klart < antal {
            match fil.read_at(&mut ut[klart..], plats + klart as u64) {
                Ok(0) => break,
                Ok(n) => klart += n,
                Err(fel) if fel.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        klart
    }
    extern "C" fn slapp(fil: *mut c_void) {
        // SAFETY: anropas en gång, när macOS är klart med filen.
        drop(unsafe { Box::from_raw(fil.cast::<File>()) });
    }
    let langd = i64::try_from(fil.metadata().ok()?.len()).ok()?;
    if langd == 0 {
        return None;
    }
    let lasning = Lasning {
        version: 0,
        pekare: null(),
        slapp_pekare: null(),
        hamta,
        slapp,
    };
    let fil = Box::into_raw(Box::new(fil));
    // SAFETY: funktionerna ovan stämmer med hur de anropas, och `lasning`
    // kopieras.
    unsafe {
        let data = Agd::ny(CGDataProviderCreateDirect(fil.cast(), langd, &lasning));
        if data.is_none() {
            drop(Box::from_raw(fil));
        }
        data
    }
}

/// Hur bilden ska vridas för att visas rätt, som i EXIF: 1 är rättvänd.
unsafe fn vridning(kalla: &Agd, nummer: usize) -> u16 {
    const SINT32: isize = 3;
    let las = || {
        let uppgifter = Agd::ny(CGImageSourceCopyPropertiesAtIndex(kalla.0, nummer, null()))?;
        let tal = CFDictionaryGetValue(uppgifter.0, kCGImagePropertyOrientation);
        let mut ut = 0i32;
        let klart = !tal.is_null() && CFNumberGetValue(tal, SINT32, (&raw mut ut).cast()) != 0;
        klart.then_some(ut)
    };
    las().and_then(|v| u16::try_from(v).ok()).unwrap_or(1)
}

/// Förminskar, räknar om till sRGB, vrider och skriver bilden som en BMP.
unsafe fn rita(bild: &Agd, vridning: u16, hojd: u32) -> Option<Vec<u8>> {
    /// Blått, grönt, rött och en oanvänd byte.
    const BGRX: u32 = 6 | 2 << 12;
    const INGEN: i32 = 1;
    const HOG: i32 = 3;
    let hel = (CGImageGetWidth(bild.0), CGImageGetHeight(bild.0));
    let hel = (u32::try_from(hel.0).ok()?, u32::try_from(hel.1).ok()?);
    let liten = forminskad(hel.0, hel.1, vridning, hojd)?;
    let (b, h) = (liten.0 as usize, liten.1 as usize);
    let mut punkter = vec![0u8; b.checked_mul(h)?.checked_mul(4)?];
    let rymd = Agd::ny(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
    {
        let yta = Agd::ny(CGBitmapContextCreate(
            punkter.as_mut_ptr().cast(),
            b,
            h,
            8,
            b * 4,
            rymd.0,
            BGRX,
        ))?;
        let del = CGRect {
            x: 0.0,
            y: 0.0,
            b: b as f64,
            h: h as f64,
        };
        // Genomskinliga delar blir vita.
        CGContextSetRGBFillColor(yta.0, 1.0, 1.0, 1.0, 1.0);
        CGContextFillRect(yta.0, del);
        CGContextSetInterpolationQuality(yta.0, if liten == hel { INGEN } else { HOG });
        CGContextDrawImage(yta.0, del, bild.0);
    }
    let bgr: Vec<u8> = punkter
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    Some(bmp(b, h, vridning, &bgr))
}
