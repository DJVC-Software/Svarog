//! Le panneau « Textes » (SV-426) : une vignette de modèle cliquée pose un
//! texte habillé à la tête de lecture, sur la piste de titres ; sans piste
//! de titres, la fenêtre en demande une d'abord. Le projet titré est celui
//! de `titles.rs`.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::mouse::{accepts, edits};
use super::titles::{layer_edits, titling};
use super::{FAMILY, Shown, TestResult};

/// L'onglet « Textes » ouvert, puis la vignette `name` cliquée.
fn pick(shown: &mut Shown, name: &str) -> TestResult {
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Textes")
        .click();
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(Role::Button, name)
        .click();
    shown.harness.step();
    shown.until_answered()
}

/// La vignette « Néon » envoie un seul `create` à la tête de lecture, sur
/// la piste Titres, habillé du modèle `neon`.
///
/// La mutation qu'elle tue, dans `client/write/request/layer.rs` : le
/// modèle du `create` jamais écrit.
#[test]
fn a_thumbnail_sends_one_create_dressed_in_its_preset() -> TestResult {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    pick(&mut shown, "Néon")?;
    let style = json!({
        "font_family": FAMILY, "size_px": 64, "color": "#ffffffff", "align": "center",
    });
    let create = json!({
        "op": "create", "track_id": "10", "content": "Ton texte", "style": style,
        "range": { "start": "0/1", "duration": "3/1" }, "preset": "neon",
    });
    assert_eq!(layer_edits(&shown), [create]);
    Ok(())
}

/// Sans piste de titres, une vignette demande d'abord une piste de
/// titres, et rien d'autre tant que la scène relue ne la montre pas.
///
/// La mutation qu'elle tue, dans `window/lettering.rs` : la piste jamais
/// demandée, le texte oublié sans un mot.
#[test]
fn a_thumbnail_without_a_title_track_asks_for_one_first() -> TestResult {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    pick(&mut shown, "Minimal")?;
    let added = edits(&shown);
    assert_eq!(added.len(), 1, "{added:?}");
    assert_eq!(added[0]["op"], json!("add_track"));
    assert_eq!(added[0]["kind"], json!("text"));
    assert!(layer_edits(&shown).is_empty());
    Ok(())
}
