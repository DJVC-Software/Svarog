//! Les motifs du schéma, contre le vrai lecteur de chaque scalaire.
//!
//! Chaque texte est jugé deux fois : par `serde` sur le vrai type — la seule
//! autorité — et par boon sur le `$def` que le schéma publie. Les motifs sont
//! ce que le schéma dit de plus que « c'est une chaîne » ; sans cette épreuve,
//! rien ne dirait qu'ils disent la même chose que le domaine.
//!
//! Les sept frontières qui séparent les trois motifs rationnels sont ici, et
//! c'est ce qui les rend capables de tomber : `"-1/3"` sépare `Timecode` de
//! `Ratio`, `"0/1"` sépare `Ratio` de `FrameRate`, et la casse sépare `Rgba`
//! (qui lit les deux) de `Digest` (qui n'en lit qu'une).

use std::error::Error as StdError;

use serde::de::DeserializeOwned;
use serde_json::Value;
use svarog_media::Digest;
use svarog_speech::LanguageTag;
use svarog_timeline::{FrameRate, Ratio, Rgba, Timecode};

/// Un `$def` et les textes sur lesquels son motif se mesure.
pub struct Corpus {
    /// Le nom du `$def` dans le schéma publié.
    pub def: &'static str,
    /// Les textes à juger.
    pub texts: &'static [&'static str],
}

/// `Timecode` : un numérateur signé, un dénominateur non nul, pas d'écriture
/// alternative d'une même valeur.
pub const TIMECODES: &[&str] = &[
    "0/1",
    "1/2",
    "-1/3",
    "1600/48000",
    "2/4",
    "9223372036854775807/1",
    "9223372036854775808/1",
    "+1/2",
    "1/+2",
    "01/2",
    "1/02",
    "-0/1",
    "--1/2",
    " 1/2",
    "1/2 ",
    "1.5",
    "1/2/3",
    "1/0",
    "1",
    "/2",
    "1/",
    "",
    "1/4294967296",
];

/// `Ratio` : comme un `Timecode` mais jamais négatif.
pub const RATIOS: &[&str] = &[
    "0/1", "1/1", "1/2", "2/4", "-1/2", "-0/1", "0/0", "3/1", "1.5",
];

/// `FrameRate` : comme un `Ratio` mais jamais nul.
pub const RATES: &[&str] = &["25/1", "24000/1001", "0/1", "-25/1", "1/0", "30", "25/1 "];

/// `Rgba` : huit chiffres hexadécimaux derrière un dièse, les deux casses.
pub const COLORS: &[&str] = &[
    "#ffffffff",
    "#FF0000FF",
    "#f00f",
    "#ff0000ffff",
    "ff0000ff",
    "#+f8000cc",
    "#gg0000ff",
    "",
];

/// `Digest` : soixante-quatre chiffres hexadécimaux, minuscules seulement.
pub const DIGESTS: &[&str] = &[
    "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
    "AF1349B9F5F9A1A6A0404DEA36DCC9499BCB25C9ADC112B7CC9A93CAE41F3262",
    "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f326",
    "0000000000000000000000000000000000000000000000000000000000000000",
];

/// `LanguageTag` : une langue, une écriture facultative, une région
/// facultative — deux lettres ou trois chiffres.
pub const TAGS: &[&str] = &[
    "fr",
    "srp",
    "sr-Latn",
    "sr-RS",
    "sr-Latn-RS",
    "SR-latn-rs",
    "es-419",
    "fr-FR-u-ca",
    "f",
    "abcd",
    "sr-Latn-RS-x",
    "sr--RS",
    "fr-abc",
];

/// Les six corpus, dans l'ordre où le schéma les publie.
#[must_use]
pub fn all() -> Vec<Corpus> {
    [
        ("Timecode", TIMECODES),
        ("Ratio", RATIOS),
        ("FrameRate", RATES),
        ("Rgba", COLORS),
        ("Digest", DIGESTS),
        ("LanguageTag", TAGS),
    ]
    .into_iter()
    .map(|(def, texts)| Corpus { def, texts })
    .collect()
}

/// Ce que `serde` fait du texte sur le vrai type : la seule autorité.
///
/// # Errors
///
/// Un `$def` sans oracle : ajouter un corpus sans nommer son type ici est une
/// faute de l'épreuve, pas un résultat.
pub fn reads(def: &str, text: &str) -> Result<bool, Box<dyn StdError>> {
    Ok(match def {
        "Timecode" => reads_as::<Timecode>(text),
        "Ratio" => reads_as::<Ratio>(text),
        "FrameRate" => reads_as::<FrameRate>(text),
        "Rgba" => reads_as::<Rgba>(text),
        "Digest" => reads_as::<Digest>(text),
        "LanguageTag" => reads_as::<LanguageTag>(text),
        other => return Err(format!("$def sans oracle : {other}").into()),
    })
}

fn reads_as<T: DeserializeOwned>(text: &str) -> bool {
    serde_json::from_value::<T>(Value::String(text.to_owned())).is_ok()
}
