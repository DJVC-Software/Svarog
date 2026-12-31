//! Ce que la grammaire des étiquettes accepte, corrige et refuse, et ce
//! que l'aller-retour JSON en garde.

use std::error::Error as StdError;
use std::hash::{BuildHasher, RandomState};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

#[test]
fn parse_accepts_language_script_and_region_in_that_order() -> TestResult {
    for text in [
        "fr",
        "sr",
        "sr-Latn",
        "sr-Cyrl",
        "en-US",
        "sr-Latn-RS",
        "es-419",
        "fra",
        "zh-Hans-CN",
    ] {
        assert_eq!(LanguageTag::parse(text)?.as_str(), text);
    }
    Ok(())
}

#[test]
fn parse_corrects_the_case_to_the_conventional_form() -> TestResult {
    for (text, conventional) in [
        ("FR", "fr"),
        ("SR-latn", "sr-Latn"),
        ("sr-LATN-rs", "sr-Latn-RS"),
        ("en-us", "en-US"),
    ] {
        assert_eq!(LanguageTag::parse(text)?.as_str(), conventional, "{text}");
    }
    let written_by_hand = LanguageTag::parse("SR-latn-rs")?;
    let conventional = LanguageTag::parse("sr-Latn-RS")?;
    assert_eq!(written_by_hand, conventional);
    let hasher = RandomState::new();
    assert_eq!(
        hasher.hash_one(&written_by_hand),
        hasher.hash_one(&conventional)
    );
    Ok(())
}

#[test]
fn parse_refuses_anything_beyond_language_script_and_region() {
    for text in [
        "xx-YY-zz",
        "",
        "f",
        "abcd",
        "fr-",
        "-fr",
        "fr--FR",
        "fr_FR",
        " fr",
        "fr-FR-Latn",
        "fr-Latn-Cyrl",
        "fr-FR-FR",
        "de-1996",
        "ca-ES-valencia",
        "zh-cmn-Hans",
        "x-private",
        "123",
        "fr-12",
        "fr-1234",
        "fr-Été",
    ] {
        assert_eq!(
            LanguageTag::parse(text),
            Err(Error::InvalidLanguageTag {
                text: text.to_owned()
            }),
            "{text:?}"
        );
    }
    assert_eq!(
        LanguageTag::parse("xx-YY-zz").map_err(|error| error.to_string()),
        Err("« xx-YY-zz » n'est pas une étiquette de langue".to_owned())
    );
}

#[test]
fn accessors_split_the_subtags() -> TestResult {
    for (text, language, script, region) in [
        ("fr", "fr", None, None),
        ("sr-Latn", "sr", Some("Latn"), None),
        ("en-US", "en", None, Some("US")),
        ("sr-Latn-RS", "sr", Some("Latn"), Some("RS")),
        ("es-419", "es", None, Some("419")),
    ] {
        let tag: LanguageTag = text.parse()?;
        assert_eq!(tag.language(), language, "{text}");
        assert_eq!(tag.script(), script, "{text}");
        assert_eq!(tag.region(), region, "{text}");
        assert_eq!(tag.to_string(), text);
    }
    Ok(())
}

#[test]
fn json_is_the_tag_and_round_trips_in_the_conventional_form() -> TestResult {
    let tag = LanguageTag::parse("sr-Latn")?;
    let json = serde_json::to_string(&tag)?;
    assert_eq!(json, "\"sr-Latn\"");
    assert_eq!(serde_json::from_str::<LanguageTag>(&json)?, tag);
    assert_eq!(
        serde_json::from_str::<LanguageTag>("\"SR-LATN\"")?,
        tag,
        "la casse d'un fichier est corrigée comme celle d'un argument"
    );
    Ok(())
}

#[test]
fn json_refuses_an_invalid_tag_with_the_domain_message() {
    let refused =
        serde_json::from_str::<LanguageTag>("\"xx-YY-zz\"").map_err(|error| error.to_string());
    assert_eq!(
        refused,
        Err("« xx-YY-zz » n'est pas une étiquette de langue".to_owned())
    );
}
