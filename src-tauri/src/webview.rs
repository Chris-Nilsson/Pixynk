//! Det som begränsar fönstret.

use tauri::Url;

/// Stänger av det i WebView2 som annars kan kontakta Microsoft.
/// Den första raden är Tauris egna standardval, som annars skrivs över.
pub const WEBVIEW_FLAGGOR: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
     --disable-background-networking --disable-component-update --disable-sync \
     --no-first-run --no-pings";

/// Bara appens egna, inbyggda sidor får visas.
pub fn ar_egen_sida(url: &Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" => url.host_str() == Some("tauri.localhost"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tillaten(url: &str) -> bool {
        ar_egen_sida(&Url::parse(url).unwrap())
    }

    #[test]
    fn egna_sidor_ar_tillatna() {
        assert!(tillaten("http://tauri.localhost/index.html"));
        assert!(tillaten("tauri://localhost/index.html"));
    }

    #[test]
    fn andra_sidor_ar_sparrade() {
        for url in [
            "https://example.com/",
            "http://tauri.localhost.example.com/",
            "http://localhost/",
            "file:///C:/",
            "data:text/html,hej",
        ] {
            assert!(!tillaten(url), "{url}");
        }
    }
}
