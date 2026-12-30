#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod foljare;
mod kommandon;
mod kopiering;
mod notis;
mod schema;
mod uppgift;
mod verifiering;
mod webview;

use std::path::PathBuf;
use std::sync::Arc;

use karna::exiftool::Exiftool;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tjanst::lager::Lager;

use kopiering::Kopiering;
use schema::Korare;
use webview::{ar_egen_sida, WEBVIEW_FLAGGOR};

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            kommandon::start,
            kommandon::profiler,
            kommandon::spara,
            kommandon::ta_bort,
            kommandon::mappstart,
            kommandon::visa_mapp,
            kommandon::valj_mapp,
            kommandon::grenar,
            kommandon::jamfor,
            kommandon::lage,
            kommandon::avbryt,
            kommandon::pausat,
            kommandon::stoppa_pausat,
            kommandon::lika,
            kommandon::bild,
            kommandon::bilduppgifter,
            kommandon::beskriv_skillnad,
            kommandon::visa_i_utforskaren,
            kommandon::exportera,
            kommandon::valj_sprak,
            kopiering::kopieringsval,
            kopiering::tillat_kopiering,
            kopiering::tillat_papperskorg,
            kopiering::tillat_natverk,
            kopiering::valj_korgplats,
            kopiering::forbered_kopiering,
            kopiering::kopiera,
            kopiering::fortsatt_kopiering,
            kopiering::kopieringslage,
            kopiering::avbryt_kopiering,
            kopiering::rapporter,
            kopiering::las_rapport,
            kopiering::las_korning,
            kopiering::jamfor_versioner,
            kopiering::rapportkorg,
            kopiering::visa_fil,
            kopiering::angra_kopiering,
            kopiering::flytta_till_papperskorgen,
            kopiering::papperskorg,
            kopiering::aterstall,
            kopiering::byt_tillbaka,
            kopiering::radera,
            kopiering::visa_korgfil,
            kopiering::visa_korgmapp,
            verifiering::verifierat,
            verifiering::verifiera,
            verifiering::verifieringslage,
            verifiering::avbryt_verifiering,
            verifiering::godkann_fynd,
            verifiering::visa_fynd,
            schema::scheman,
            schema::spara_schema,
            schema::pausa_schema,
            schema::radera_schema,
            schema::kor_schema,
            schema::stoppa_schema,
            schema::schema_sett,
            schema::schemats_filer,
        ])
        .setup(|app| {
            // Här sparar även WebView2 sina filer. Därför kan mappen aldrig
            // ligga i en mapp som jämförs, se `Lager::kontrollera`.
            let egen_mapp = app.path().app_local_data_dir()?;
            let mut programmapp = std::env::current_exe()?;
            programmapp.pop();
            let exiftool = Exiftool::i(&programmapp.join("exiftool"));
            let lager = Lager::ny(egen_mapp.clone());
            let bildsynk = kommandon::App::ny(lager.clone(), exiftool);
            app.manage(Arc::clone(&bildsynk));
            app.manage(verifiering::Verifiering::default());
            // Rapporterna från det tidigare programmet Bildsynk Kopiera ligger
            // redan här, så att de går att läsa även i fortsättningen.
            let loggar = egen_mapp
                .with_file_name("se.bildsynk.kopiera")
                .join("Loggar");
            let kopiering = Kopiering::ny(programmapp.join("rclone"), loggar, lager);
            app.manage(Arc::clone(&kopiering));
            let korare = Korare {
                app: bildsynk,
                kopiering,
            };
            app.manage(korare.clone());
            let vid_klick = (app.handle().clone(), egen_mapp.clone(), korare.clone());
            notis::vid_klick(move |korning| {
                let (app, egen_mapp, korare) = vid_klick.clone();
                let korning = korning.to_owned();
                // Windows väntar på svaret, och fönstret kan dröja.
                std::thread::spawn(move || visa_korningen(&app, egen_mapp, korare, &korning));
            });
            if !std::env::args().any(|argument| argument == uppgift::ARGUMENT) {
                oppna_fonstret(app.handle(), egen_mapp, korare)?;
                return Ok(());
            }
            // Windows har startat programmet för schemats skull. Fönstret
            // öppnas bara om användaren behöver titta på något.
            let app = app.handle().clone();
            std::thread::spawn(move || {
                let oppet = || app.get_webview_window(FONSTER).is_some();
                let titta = korare.kor_fran_windows(oppet);
                // Användaren kan ha öppnat fönstret från en notis.
                if !oppet() && (!titta || oppna_fonstret(&app, egen_mapp, korare).is_err()) {
                    app.exit(0);
                }
            });
            Ok(())
        })
        // Rclone skulle annars fortsätta utan att kopiorna kontrolleras, och en
        // rapport skulle sluta mitt i.
        .on_window_event(|fonster, handelse| {
            if let WindowEvent::CloseRequested { api, .. } = handelse {
                if fonster.state::<Arc<Kopiering>>().vill_stanga() {
                    api.prevent_close();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Pixynk kunde inte starta");
}

const FONSTER: &str = "main";

/// Visar rapporten över en körning när användaren har klickat på dess notis.
fn visa_korningen(app: &AppHandle, egen_mapp: PathBuf, korare: Korare, korning: &str) {
    // Numret hamnar i ett skript, så det får inte vara något annat.
    let korning = match korning.bytes().all(|tecken| tecken.is_ascii_digit()) {
        true => korning,
        false => "",
    };
    let Some(fonster) = app.get_webview_window(FONSTER) else {
        korare.app.borja_med(korning);
        let _ = oppna_fonstret(app, egen_mapp, korare);
        return;
    };
    let _ = fonster.unminimize();
    let _ = fonster.set_focus();
    if !korning.is_empty() {
        let _ = fonster.eval(format!(
            "window.dispatchEvent(new CustomEvent('visakorning', {{ detail: '{korning}' }}))"
        ));
    }
}

fn oppna_fonstret(app: &AppHandle, egen_mapp: PathBuf, korare: Korare) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, FONSTER, WebviewUrl::default())
        .title(format!("Pixynk {}", karna::VERSION))
        .inner_size(1280.0, 800.0)
        .min_inner_size(900.0, 560.0)
        .additional_browser_args(WEBVIEW_FLAGGOR)
        .data_directory(egen_mapp)
        .on_navigation(ar_egen_sida)
        .build()?;
    let lager = korare.app.lager.clone();
    // Appen kan ligga i en annan mapp än sist, till exempel efter ett byte av
    // version. Går det inte syns det på schemats sida.
    std::thread::spawn(move || uppgift::uppdatera(&lager, false));
    korare.bevaka();
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Windows visar versionen i tauri.conf.json som filens egenskaper.
    #[test]
    fn versionen_ar_samma_overallt() {
        let rad = format!("\"version\": \"{}\"", karna::VERSION);
        assert!(include_str!("../tauri.conf.json").contains(&rad));
    }
}
