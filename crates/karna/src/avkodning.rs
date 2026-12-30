//! Avkodar bilder och film med det som ingår i Windows: Windows Imaging
//! Component och Media Foundation.
//!
//! Windows får aldrig filens sökväg, bara en ström som kan läsas men inte
//! skrivas. Resultatet är en BMP i minnet, i färgrymden sRGB.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::fs::FileExt;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use windows::core::{implement, s, w, Interface, Ref, Result, GUID, HRESULT, PCSTR};
use windows::Win32::Foundation::{
    E_FAIL, E_NOTIMPL, STG_E_ACCESSDENIED, STG_E_INVALIDFUNCTION, S_OK,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGR,
    IWICBitmapFrameDecode, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFByteStream, IMFMediaType, IMFSample, IMFSourceReader, MFMediaType_Video,
    MFVideoFormat_RGB32, MFSTARTUP_LITE, MF_BYTESTREAM_ORIGIN_NAME, MF_MT_DEFAULT_STRIDE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_PIXEL_ASPECT_RATIO,
    MF_MT_SUBTYPE, MF_MT_VIDEO_ROTATION, MF_PD_DURATION, MF_SOURCE_READERF_ENDOFSTREAM,
    MF_SOURCE_READERF_ERROR, MF_SOURCE_READER_ALL_STREAMS,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READER_MEDIASOURCE, MF_VERSION,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoIncrementMTAUsage, ISequentialStream_Impl, IStream, IStream_Impl,
    CLSCTX_INPROC_SERVER, LOCKTYPE, STATFLAG, STATSTG, STGC, STGTY_STREAM, STREAM_SEEK,
    STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::Variant::{VT_I8, VT_UI2, VT_UI8};

/// Tid i film räknas i steg om 100 nanosekunder.
const SEKUND: u64 = 10_000_000;

/// Så många rutor avkodas som mest för att hitta en att visa.
const MAX_RUTOR: usize = 60;

/// Bilden i en TIFF, HEIC eller annan fil som Windows kan avkoda.
pub fn bild(fil: File, hojd: u32) -> Option<Vec<u8>> {
    starta_com().ok()?;
    // SAFETY: COM är startat, och strömmen lever så länge avkodaren gör det.
    unsafe { ur_bild(&Strom::ny(fil).ok()?.into(), hojd) }.ok()
}

/// En ruta från början av en film.
pub fn film(fil: File, hojd: u32) -> Option<Vec<u8>> {
    starta_com().ok()?;
    // SAFETY: som ovan. Media Foundation är startat om det finns.
    unsafe { ur_film(mediafoundation()?, &Strom::ny(fil).ok()?.into(), hojd) }.ok()
}

/// Startar COM för alla trådar som inte har valt något eget.
fn starta_com() -> Result<()> {
    static STARTAD: OnceLock<Result<()>> = OnceLock::new();
    STARTAD
        // SAFETY: anropet har inga villkor. COM stoppas aldrig medan appen är igång.
        .get_or_init(|| unsafe { CoIncrementMTAUsage() }.map(|_| ()))
        .clone()
}

/// Filen som en ström för Windows. Allt som skulle ändra den nekas.
#[implement(IStream)]
struct Strom {
    fil: Arc<File>,
    langd: u64,
    plats: Mutex<u64>,
}

impl Strom {
    fn ny(fil: File) -> std::io::Result<Self> {
        Ok(Self {
            langd: fil.metadata()?.len(),
            fil: Arc::new(fil),
            plats: Mutex::new(0),
        })
    }
}

impl ISequentialStream_Impl for Strom_Impl {
    fn Read(&self, till: *mut c_void, antal: u32, last: *mut u32) -> HRESULT {
        if till.is_null() {
            return STG_E_INVALIDFUNCTION;
        }
        // SAFETY: den som anropar lovar att bufferten rymmer `antal` byte.
        let buffert = unsafe { std::slice::from_raw_parts_mut(till.cast::<u8>(), antal as usize) };
        let mut plats = self.plats.lock().unwrap_or_else(PoisonError::into_inner);
        let mut klart = 0;
        while klart < buffert.len() {
            match self.fil.seek_read(&mut buffert[klart..], *plats) {
                Ok(0) => break,
                Ok(n) => {
                    klart += n;
                    *plats += n as u64;
                }
                Err(_) => return E_FAIL,
            }
        }
        if !last.is_null() {
            // SAFETY: pekaren är inte null och pekar på anroparens svar.
            unsafe { last.write(klart as u32) };
        }
        S_OK
    }

    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

impl IStream_Impl for Strom_Impl {
    fn Seek(&self, steg: i64, fran: STREAM_SEEK, ny: *mut u64) -> Result<()> {
        let mut plats = self.plats.lock().unwrap_or_else(PoisonError::into_inner);
        let bas = match fran {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => *plats,
            STREAM_SEEK_END => self.langd,
            _ => return Err(STG_E_INVALIDFUNCTION.into()),
        };
        *plats = bas.checked_add_signed(steg).ok_or(STG_E_INVALIDFUNCTION)?;
        if !ny.is_null() {
            // SAFETY: pekaren är inte null och pekar på anroparens svar.
            unsafe { ny.write(*plats) };
        }
        Ok(())
    }

    fn SetSize(&self, _: u64) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }

    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }

    fn Revert(&self) -> Result<()> {
        Ok(())
    }

    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }

    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }

    fn Stat(&self, svar: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if svar.is_null() {
            return Err(STG_E_INVALIDFUNCTION.into());
        }
        let uppgifter = STATSTG {
            r#type: STGTY_STREAM.0 as u32,
            cbSize: self.langd,
            ..STATSTG::default()
        };
        // SAFETY: pekaren är inte null och pekar på anroparens svar.
        unsafe { svar.write(uppgifter) };
        Ok(())
    }

    fn Clone(&self) -> Result<IStream> {
        let plats = *self.plats.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(Strom {
            fil: Arc::clone(&self.fil),
            langd: self.langd,
            plats: Mutex::new(plats),
        }
        .into())
    }
}

unsafe fn fabrik() -> Result<IWICImagingFactory> {
    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
}

unsafe fn ur_bild(strom: &IStream, hojd: u32) -> Result<Vec<u8>> {
    let fabrik = fabrik()?;
    let avkodare = fabrik.CreateDecoderFromStream(strom, null(), WICDecodeMetadataCacheOnDemand)?;
    let ruta = avkodare.GetFrame(0)?;
    let vridning = vridning(&ruta);
    // En profil som Windows inte klarar får inte hindra att bilden visas.
    i_srgb(&fabrik, &ruta)
        .and_then(|kalla| rita(&fabrik, &kalla, None, vridning, hojd))
        .or_else(|_| {
            rita(
                &fabrik,
                &utan_profil(&fabrik, &ruta.cast()?)?,
                None,
                vridning,
                hojd,
            )
        })
}

/// Räknar om färgerna från bildens egen färgprofil till sRGB.
unsafe fn i_srgb(
    fabrik: &IWICImagingFactory,
    ruta: &IWICBitmapFrameDecode,
) -> Result<IWICBitmapSource> {
    let mut antal = 0;
    // Windows svarar med antalet bara om listan är null, inte om den är tom.
    let hamta = Interface::vtable(ruta).GetColorContexts;
    hamta(ruta.as_raw(), 0, null_mut(), &mut antal).ok()?;
    if antal == 0 {
        return utan_profil(fabrik, &ruta.cast()?);
    }
    let mut profiler = Vec::new();
    for _ in 0..antal {
        profiler.push(Some(fabrik.CreateColorContext()?));
    }
    ruta.GetColorContexts(&mut profiler, &mut antal)?;
    let srgb = fabrik.CreateColorContext()?;
    srgb.InitializeFromExifColorSpace(1)?;
    let omrakna = |kalla: &IWICBitmapSource| -> Result<IWICBitmapSource> {
        let omraknad = fabrik.CreateColorTransformer()?;
        omraknad.Initialize(
            kalla,
            profiler[0].as_ref(),
            &srgb,
            &GUID_WICPixelFormat24bppBGR,
        )?;
        omraknad.cast()
    };
    let kalla = ruta.cast()?;
    // Windows räknar inte om från 16 bitar per färg direkt till 8.
    omrakna(&kalla).or_else(|_| omrakna(&utan_profil(fabrik, &kalla)?))
}

unsafe fn utan_profil(
    fabrik: &IWICImagingFactory,
    kalla: &IWICBitmapSource,
) -> Result<IWICBitmapSource> {
    let omraknad = fabrik.CreateFormatConverter()?;
    omraknad.Initialize(
        kalla,
        &GUID_WICPixelFormat24bppBGR,
        WICBitmapDitherTypeNone,
        None,
        0.0,
        WICBitmapPaletteTypeCustom,
    )?;
    omraknad.cast()
}

/// Hur en TIFF eller JPEG ska vridas för att visas rätt, som i EXIF: 1 är rättvänd.
unsafe fn vridning(ruta: &IWICBitmapFrameDecode) -> u16 {
    let las = || -> Result<u16> {
        let mut varde = PROPVARIANT::default();
        let uppgifter = ruta.GetMetadataQueryReader()?;
        // En TIFF och en JPEG har uppgiften på olika platser.
        uppgifter
            .GetMetadataByName(w!("/ifd/{ushort=274}"), &mut varde)
            .or_else(|_| uppgifter.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut varde))?;
        let del = &varde.Anonymous.Anonymous;
        let tal = if del.vt == VT_UI2 {
            del.Anonymous.uiVal
        } else {
            1
        };
        PropVariantClear(&mut varde)?;
        Ok(tal)
    };
    las().unwrap_or(1)
}

/// Förminskar, vrider och skriver bilden som en BMP. `form` är måtten som
/// bilden ska ha, om bildpunkterna inte är kvadratiska.
unsafe fn rita(
    fabrik: &IWICImagingFactory,
    kalla: &IWICBitmapSource,
    form: Option<(u32, u32)>,
    vridning: u16,
    hojd: u32,
) -> Result<Vec<u8>> {
    let (mut b, mut h) = (0, 0);
    kalla.GetSize(&mut b, &mut h)?;
    let (b, h) = form.unwrap_or((b, h));
    if b == 0 || h == 0 || hojd == 0 {
        return Err(E_FAIL.into());
    }
    // Den vridna bilden ska rymmas i höjden, och ett panorama i bredden.
    let pa_sidan = (5..=8).contains(&vridning);
    let (vb, vh) = if pa_sidan { (h, b) } else { (b, h) };
    let skala = (f64::from(hojd) / f64::from(vh))
        .min(f64::from(hojd) * 3.0 / f64::from(vb))
        .min(1.0);
    let matt = |langd: u32| ((f64::from(langd) * skala).round() as u32).max(1);
    let liten = fabrik.CreateBitmapScaler()?;
    liten.Initialize(kalla, matt(b), matt(h), WICBitmapInterpolationModeFant)?;
    let klar = utan_profil(fabrik, &liten.cast()?)?;

    let (mut b, mut h) = (0, 0);
    klar.GetSize(&mut b, &mut h)?;
    let mut punkter = vec![0; (b * h * 3) as usize];
    klar.CopyPixels(null(), b * 3, &mut punkter)?;
    Ok(bmp(b as usize, h as usize, vridning, &punkter))
}

/// En okomprimerad bild med 24 bitar per punkt och den översta raden först.
fn bmp(b: usize, h: usize, vridning: u16, punkter: &[u8]) -> Vec<u8> {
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

type SkapaAttribut = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
type SkapaTyp = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type SkapaByteStrom = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
type SkapaLasare = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;

/// Hämtas när en film ska visas. En del utgåvor av Windows saknar Media
/// Foundation, och där skulle appen annars inte gå att starta.
struct MediaFoundation {
    attribut: SkapaAttribut,
    typ: SkapaTyp,
    bytestrom: SkapaByteStrom,
    lasare: SkapaLasare,
}

fn mediafoundation() -> Option<&'static MediaFoundation> {
    static MF: OnceLock<Option<MediaFoundation>> = OnceLock::new();
    // SAFETY: biblioteken hämtas bara ur Windows egen mapp och släpps aldrig.
    // Typerna stämmer med hur Microsoft beskriver funktionerna.
    MF.get_or_init(|| unsafe {
        let plattform =
            LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let las = LoadLibraryExW(w!("mfreadwrite.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let hitta = |i, namn: PCSTR| GetProcAddress(i, namn);
        type Starta = unsafe extern "system" fn(u32, u32) -> HRESULT;
        type Funktion = unsafe extern "system" fn() -> isize;
        let starta = std::mem::transmute::<Funktion, Starta>(hitta(plattform, s!("MFStartup"))?);
        starta(MF_VERSION, MFSTARTUP_LITE).ok().ok()?;
        Some(MediaFoundation {
            attribut: std::mem::transmute::<Funktion, SkapaAttribut>(hitta(
                plattform,
                s!("MFCreateAttributes"),
            )?),
            typ: std::mem::transmute::<Funktion, SkapaTyp>(hitta(
                plattform,
                s!("MFCreateMediaType"),
            )?),
            bytestrom: std::mem::transmute::<Funktion, SkapaByteStrom>(hitta(
                plattform,
                s!("MFCreateMFByteStreamOnStream"),
            )?),
            lasare: std::mem::transmute::<Funktion, SkapaLasare>(hitta(
                las,
                s!("MFCreateSourceReaderFromByteStream"),
            )?),
        })
    })
    .as_ref()
}

/// Tar emot ett nytt gränssnitt från en funktion som skapar ett.
unsafe fn ny<T: Interface>(skapa: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Result<T> {
    let mut pekare = null_mut();
    skapa(&mut pekare).ok()?;
    if pekare.is_null() {
        return Err(E_FAIL.into());
    }
    Ok(T::from_raw(pekare))
}

const FILM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

unsafe fn ur_film(mf: &MediaFoundation, strom: &IStream, hojd: u32) -> Result<Vec<u8>> {
    let byte: IMFByteStream = ny(|ut| (mf.bytestrom)(strom.as_raw(), ut))?;
    // Windows känner igen formatet på innehållet. Namnet behövs men stämmer inte
    // med något på disken.
    if let Ok(egenskaper) = byte.cast::<IMFAttributes>() {
        let _ = egenskaper.SetString(&MF_BYTESTREAM_ORIGIN_NAME, w!("film"));
    }
    let val: IMFAttributes = ny(|ut| (mf.attribut)(ut, 1))?;
    val.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
    let lasare: IMFSourceReader = ny(|ut| (mf.lasare)(byte.as_raw(), val.as_raw(), ut))?;
    // Ljudet avkodas inte.
    lasare.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
    lasare.SetStreamSelection(FILM, true)?;
    let ursprung = lasare.GetNativeMediaType(FILM, 0)?;
    let rgb: IMFMediaType = ny(|ut| (mf.typ)(ut))?;
    rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
    lasare.SetCurrentMediaType(FILM, None, &rgb)?;

    // Den allra första rutan är ofta svart.
    let mal = langd(&lasare).unwrap_or(0).min(2 * SEKUND) / 2;
    let ruta = match hitta_ruta(&lasare, mal)? {
        Some(ruta) => ruta,
        None => hitta_ruta(&lasare, 0)?.ok_or(E_FAIL)?,
    };
    let (typ, vridning) = (lasare.GetCurrentMediaType(FILM)?, filmvridning(&ursprung));
    let (b, h, punkter) = rgb32(&typ, &ruta)?;
    let fabrik = fabrik()?;
    let bitmap =
        fabrik.CreateBitmapFromMemory(b, h, &GUID_WICPixelFormat32bppBGR, b * 4, &punkter)?;
    rita(
        &fabrik,
        &bitmap.cast()?,
        Some(form(&typ, b, h)),
        vridning,
        hojd,
    )
}

/// Filmens längd.
unsafe fn langd(lasare: &IMFSourceReader) -> Option<u64> {
    let varde = lasare
        .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
        .ok()?;
    let del = &varde.Anonymous.Anonymous;
    (del.vt == VT_UI8).then(|| del.Anonymous.uhVal)
}

/// Den första rutan vid eller efter `mal`, eller den sista före.
unsafe fn hitta_ruta(lasare: &IMFSourceReader, mal: u64) -> Result<Option<IMFSample>> {
    let mut plats = PROPVARIANT::default();
    {
        let del = &mut *plats.Anonymous.Anonymous;
        del.vt = VT_I8;
        del.Anonymous.hVal = mal as i64;
    }
    // Går det inte att hoppa läses filmen från början.
    let _ = lasare.SetCurrentPosition(&GUID::zeroed(), &plats);
    let mut senaste = None;
    for _ in 0..MAX_RUTOR {
        let (mut lage, mut tid, mut ruta) = (0, 0, None);
        lasare.ReadSample(
            FILM,
            0,
            None,
            Some(&mut lage),
            Some(&mut tid),
            Some(&mut ruta),
        )?;
        let fanns = ruta.is_some();
        senaste = ruta.or(senaste);
        let slut = MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0;
        if lage & slut as u32 != 0 || (fanns && tid >= mal as i64) {
            break;
        }
    }
    Ok(senaste)
}

/// Bildpunkterna i en ruta, med den översta raden först och utan kanter som
/// inte ska visas.
unsafe fn rgb32(typ: &IMFMediaType, ruta: &IMFSample) -> Result<(u32, u32, Vec<u8>)> {
    let matt = typ.GetUINT64(&MF_MT_FRAME_SIZE)?;
    let (hel_b, hel_h) = ((matt >> 32) as usize, matt as u32 as usize);
    let steg = typ
        .GetUINT32(&MF_MT_DEFAULT_STRIDE)
        .map_or(hel_b as i32 * 4, |steg| steg as i32);
    let (x, y, b, h) = synlig(typ)
        .filter(|&(x, y, b, h)| b > 0 && h > 0 && x + b <= hel_b && y + h <= hel_h)
        .unwrap_or((0, 0, hel_b, hel_h));
    let buffert = ruta.ConvertToContiguousBuffer()?;
    let (mut data, mut langd) = (null_mut(), 0);
    buffert.Lock(&mut data, None, Some(&mut langd))?;
    let punkter = {
        let data = std::slice::from_raw_parts(data, langd as usize);
        let rad = steg.unsigned_abs() as usize;
        (y..y + h)
            .map(|n| {
                // Med negativt steg ligger den nedersta raden först.
                let n = if steg < 0 { hel_h - 1 - n } else { n };
                data.get(n * rad + x * 4..n * rad + (x + b) * 4)
            })
            .collect::<Option<Vec<_>>>()
            .map(|rader| rader.concat())
    };
    buffert.Unlock()?;
    Ok((b as u32, h as u32, punkter.ok_or(E_FAIL)?))
}

/// Den del av rutan som ska visas: x, y, bredd och höjd.
unsafe fn synlig(typ: &IMFMediaType) -> Option<(usize, usize, usize, usize)> {
    let mut yta = [0u8; 16];
    typ.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut yta, None)
        .ok()?;
    // Två förskjutningar som decimaltal (bråkdel, heltal), och sedan måtten.
    let kort = |i: usize| i16::from_le_bytes([yta[i], yta[i + 1]]);
    let lang = |i: usize| i32::from_le_bytes([yta[i], yta[i + 1], yta[i + 2], yta[i + 3]]);
    Some((
        kort(2).try_into().ok()?,
        kort(6).try_into().ok()?,
        lang(8).try_into().ok()?,
        lang(12).try_into().ok()?,
    ))
}

/// Måtten som rutan ska visas med. En del kameror har avlånga bildpunkter.
unsafe fn form(typ: &IMFMediaType, b: u32, h: u32) -> (u32, u32) {
    let kvot = typ.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).unwrap_or(0);
    let (x, y) = (kvot >> 32, kvot & 0xFFFF_FFFF);
    if x == 0 || y == 0 || x > 100 * y || y > 100 * x {
        return (b, h);
    }
    let bredd = u32::try_from(u64::from(b) * x / y).unwrap_or(b);
    (bredd.max(1), h)
}

/// Filmens vridning, på samma sätt som i EXIF.
unsafe fn filmvridning(typ: &IMFMediaType) -> u16 {
    match typ.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) {
        90 => 6,
        180 => 3,
        270 => 8,
        _ => 1,
    }
}
