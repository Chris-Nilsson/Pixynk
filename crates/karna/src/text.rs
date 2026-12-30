//! Text på båda språken. Fönstret väljer vilket som visas, så ett resultat
//! kan byta språk utan att mapparna jämförs igen.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sprak {
    Sv,
    En,
}

impl Sprak {
    pub fn valj<T>(self, sv: T, en: T) -> T {
        match self {
            Self::Sv => sv,
            Self::En => en,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    pub sv: String,
    pub en: String,
}

impl Text {
    pub fn ny(sv: &str, en: &str) -> Self {
        Self::av(|s| s.valj(sv, en).to_owned())
    }

    /// Skriver texten en gång på varje språk.
    pub fn av(skriv: impl Fn(Sprak) -> String) -> Self {
        Self {
            sv: skriv(Sprak::Sv),
            en: skriv(Sprak::En),
        }
    }

    /// För text som är likadan på båda språken, som ett meddelande från Windows.
    pub fn lika(text: &str) -> Self {
        Self::ny(text, text)
    }

    pub fn pa(&self, sprak: Sprak) -> &str {
        sprak.valj(&self.sv, &self.en)
    }
}

/// `format!` med en text för varje språk. Ger en `String`.
#[macro_export]
macro_rules! skriv {
    ($sprak:expr, $sv:literal, $en:literal $(, $varde:expr)* $(,)?) => {
        match $sprak {
            $crate::text::Sprak::Sv => format!($sv $(, $varde)*),
            $crate::text::Sprak::En => format!($en $(, $varde)*),
        }
    };
}
