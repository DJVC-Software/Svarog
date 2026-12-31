//! Le style des sous-titres incrustés depuis l'inspecteur d'une réplique
//! (SV-424) : un modèle, le mot à mot et ses réglages, chacun un seul
//! `subtitles_set` qui réécrit la langue, son texte tel qu'il a été lu. La
//! réplique est choisie comme dans `subtitles.rs`, où sont décrits le
//! bouchon et ses sous-titres, incrustés sous le modèle « tiktok ».

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::subtitles::{arguments, chosen};
use super::{Shown, TestResult};
use crate::client::tests::bench::outcome;
use crate::client::tests::captioning::{SRT, subtitled};
use crate::client::tests::stub::Reply;

/// Le mot à mot que lit [`sung`] : trois mots jaunes, d'un saut, sans
/// majuscules.
fn sung_karaoke() -> Value {
    json!({ "words_per_group": 3, "accent": "#ffd400ff", "scale_percent": 115,
        "entrance": "pop", "uppercase": false, "word_pop": false })
}

/// Le bouchon de [`subtitled`], dont la langue se lit déjà mot à mot.
fn sung(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    if params["name"] == "subtitles_get" {
        let style = set("tiktok", Some(sung_karaoke()))["style"].clone();
        let read = json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": SRT });
        return outcome(&read, false);
    }
    subtitled(method, params, seen)
}

/// `subtitles_set` du texte lu sous le modèle `preset` et le mot à mot
/// `karaoke`.
fn set(preset: &str, karaoke: Option<Value>) -> Value {
    let mut style = json!({ "font": "Noto Sans", "size": 48, "margin": 40, "preset": preset });
    if let Some(karaoke) = karaoke {
        style["karaoke"] = karaoke;
    }
    json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": SRT })
}

/// Un clic sur le bouton `label`, puis la réponse.
fn click(shown: &mut Shown, label: &str) -> TestResult {
    shown
        .harness
        .get_by_role_and_label(Role::Button, label)
        .click();
    shown.harness.step();
    shown.until_answered()
}

/// La vignette « Néon » réécrit la langue sous ce modèle, et rien d'autre.
///
/// La mutation qu'elle tue, dans `window/inspector/caption.rs` : le clic
/// d'une vignette jamais lu.
#[test]
fn a_thumbnail_rewrites_the_language_under_its_preset() -> TestResult {
    let mut shown = chosen(subtitled)?;
    click(&mut shown, "Néon")?;
    assert_eq!(arguments(&shown, "subtitles_set"), [set("neon", None)]);
    Ok(())
}

/// « Mot à mot » allume le surlignage avec ses défauts de vidéo
/// verticale : trois mots, jaune, grossi, d'un saut.
#[test]
fn word_by_word_turns_on_with_its_vertical_video_defaults() -> TestResult {
    let mut shown = chosen(subtitled)?;
    click(&mut shown, "Mot à mot")?;
    let karaoke = json!({
        "words_per_group": 3, "accent": "#ffd400ff", "scale_percent": 115, "entrance": "pop",
        "uppercase": false, "word_pop": false,
    });
    assert_eq!(
        arguments(&shown, "subtitles_set"),
        [set("tiktok", Some(karaoke))]
    );
    Ok(())
}

/// « Majuscules » réécrit la langue en capitales, le reste du mot à mot
/// tel qu'il a été lu.
///
/// La mutation qu'elle tue, dans `window/inspector/caption.rs` : la ligne
/// « Mots » jamais lue.
#[test]
fn capitals_rewrite_the_language_keeping_the_rest_of_the_karaoke() -> TestResult {
    let mut shown = chosen(sung)?;
    click(&mut shown, "Majuscules")?;
    let mut karaoke = sung_karaoke();
    karaoke["uppercase"] = json!(true);
    assert_eq!(
        arguments(&shown, "subtitles_set"),
        [set("tiktok", Some(karaoke))]
    );
    Ok(())
}
