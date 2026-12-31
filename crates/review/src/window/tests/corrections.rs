//! Les corrections d'une réplique depuis l'inspecteur, sur la fenêtre
//! attachée au bouchon (SV-354) : ce que chaque champ validé écrit, et ce
//! qu'un refus laisse. La réplique, « Bonjour. », est choisie comme dans
//! `subtitles.rs`, où sont décrits le bouchon et ses sous-titres.

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::TestResult;
use super::subtitles::{arguments, chosen};
use super::titles::retype;
use super::tree::{said, telling};
use crate::client::tests::bench::outcome;
use crate::client::tests::captioning::{CORRECTED, SRT, got, subtitled};
use crate::client::tests::stub::Reply;

/// `subtitles_set` tel que la fenêtre doit l'écrire, le texte `srt` sous la
/// langue, le mode et le style que le bouchon a rendus.
fn set(srt: &str) -> Value {
    let style = json!({ "font": "Noto Sans", "size": 48, "margin": 40, "preset": "tiktok" });
    json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": srt })
}

/// Le texte remplacé, puis Entrée : un seul `subtitles_set`, toute la
/// langue réécrite où seul ce texte change ; puis la fin tapée avant le
/// début, et Entrée : un seul `subtitles_set` de plus, où seule cette fin
/// change, telle qu'elle est tapée.
///
/// La mutation qu'elle tue, dans `window/inspector/cue.rs` : le champ de la
/// fin validé comme celui du début.
#[test]
fn each_field_validated_sends_one_rewrite_of_that_field() -> TestResult {
    let mut shown = chosen(subtitled)?;
    retype(&mut shown, "Texte", "Salut.")?;
    shown.until_shown("Salut.")?;
    retype(&mut shown, "Fin", "00:00:00.500")?;
    let ended = CORRECTED.replacen("--> 00:00:02,000", "--> 00:00:00,500", 1);
    assert_eq!(
        arguments(&shown, "subtitles_set"),
        [set(CORRECTED), set(&ended)]
    );
    Ok(())
}

/// Maj+Entrée passe à la ligne dans le texte, qu'Entrée valide : la ligne
/// neuve s'écrit dans la fin de ligne de la réplique.
///
/// La mutation qu'elle tue, dans `window/inspector/cue.rs` : Entrée pour
/// touche de retour du texte, qui passe à la ligne au lieu de valider.
#[test]
fn shift_enter_breaks_the_text_and_enter_sends_it() -> TestResult {
    let mut shown = chosen(subtitled)?;
    shown.harness.get_by_label("Texte").click();
    shown.harness.step();
    for key in [Key::Backspace, Key::Delete] {
        for _ in "Bonjour.".chars() {
            shown.harness.key_press(key);
        }
    }
    shown.harness.step();
    // La ligne neuve d'abord, puis la seconde ligne, puis la première après
    // un clic : sans police, le harnais ne mesure aucun glyphe, l'image
    // suivante ramène le curseur au début de sa ligne, et le clic au début
    // du champ.
    shown
        .harness
        .key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    shown.harness.step();
    shown.harness.get_by_label("Texte").type_text("toi.");
    shown.harness.step();
    shown.harness.get_by_label("Texte").click();
    shown.harness.step();
    shown.harness.get_by_label("Texte").type_text("Salut");
    shown.harness.step();
    assert!(
        arguments(&shown, "subtitles_set").is_empty(),
        "Maj+Entrée a validé"
    );
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    shown.until_answered()?;
    let broken = SRT.replacen("Bonjour.", "Salut\r\ntoi.", 1);
    assert_eq!(arguments(&shown, "subtitles_set"), [set(&broken)]);
    Ok(())
}

/// Un `subtitles_set` refusé se montre dans la barre tel que le serveur
/// l'écrit, son code puis son message, et rien d'autre ne change : la
/// rangée et l'inspecteur nomment ce qu'ils nommaient, et le champ du
/// texte, vidé et validé, montre de nouveau la réplique relue. L'arbre
/// nomme le champ par son libellé : sa valeur se lit à part.
///
/// Les mutations qu'elle tue : ce qu'une correction laisse à dire jamais
/// gardé (`domain/desk.rs`) ; le champ jamais remis à la réplique qu'il
/// montre tant qu'elle reste choisie (`window/inspector/cue.rs`).
#[test]
fn a_refused_correction_is_said_word_for_word_and_changes_nothing() -> TestResult {
    fn refused(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let refusal = json!({
            "code": "invalid_subtitles",
            "details": { "line": 3 },
            "message": "sous-titres : texte attendu",
        });
        match params["name"].as_str() {
            Some("subtitles_set") => outcome(&refusal, true),
            Some("subtitles_get") => got(SRT),
            _ => subtitled(method, params, seen),
        }
    }
    let mut shown = chosen(refused)?;
    shown.harness.step();
    let before = said(&shown);
    retype(&mut shown, "Texte", "")?;
    shown.harness.step();
    let told = ["invalid_subtitles", "sous-titres : texte attendu"];
    assert_eq!(said(&shown), telling(&before, &told));
    let text = shown.harness.get_by_label("Texte").value();
    assert_eq!(text.as_deref(), Some("Bonjour."));
    Ok(())
}
