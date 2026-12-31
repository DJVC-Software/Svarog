//! Les titres que le moniteur pose sur l'image de la lecture (SV-470,
//! `window/monitor/titles.rs`), sur la fenêtre jointe au serveur partagé
//! que le bouchon joue : la ressource porte « Ouverture », le calque 12, de
//! 0 à 2 s, dans une famille du poste ; la lecture répond `texts`, ses
//! morceaux rendus sans titres.
//!
//! Le harnais ne peint aucun pixel : l'épreuve lit les formes de l'image,
//! et la texture du titre parmi elles, à sa taille d'écran.

use std::sync::{Arc, OnceLock};

use egui::epaint::{ClippedShape, Shape};
use egui::{Key, TextureId};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use svarog_render::FontIndex;

use super::export::ticked;
use super::playing::still;
use super::titles::choose;
use super::{Shown, TestResult, WIDE};
use crate::client::tests::bench::{Bench, current, like_main, outcome};
use crate::client::tests::stub::{Answers, Reply};

/// Les familles que les postes d'épreuve portent, la première du poste
/// servant (`overlay/tests`).
const FAMILIES: [&str; 4] = ["Liberation Sans", "Arial", "DejaVu Sans", "Noto Sans"];

/// Le nom des textures des titres de la lecture.
const TEXTURE: &str = "titre de la lecture";

/// La piste Titres et « Ouverture » dans `family`, ajoutées à la
/// ressource.
fn titled(state: &mut Value, family: &str) {
    let titles = json!({
        "id": 10, "kind": "Text", "name": "Titres", "muted": false, "locked": false,
        "clips": [], "transitions": {},
        "layers": [{
            "id": 12, "range": { "start": "0/1", "duration": "2/1" }, "content": "Ouverture",
            "style": {
                "font_family": family, "size_px": 96, "color": "#ffffffff",
                "outline": null, "background": null, "align": "Center",
            },
            "anchor": "Center", "position": ["1/2", "1/2"],
        }],
    });
    if let Some(tracks) = state["timeline"]["tracks"].as_array_mut() {
        tracks.push(titles);
    }
    state["timeline"]["ids"]["next"] = json!(13);
}

/// Le projet titré dans la famille du poste ; la lecture prête d'un coup,
/// ses morceaux sans titres.
fn lettering(method: &str, params: &Value) -> Reply {
    let family = chosen().1.unwrap_or(FAMILIES[0]);
    let played = json!({
        "status": "ready", "duration": "2/1", "width": 2, "height": 2,
        "sources": [{ "media_id": "1", "file": "/lecture/son.wav" }],
        "pieces": [{ "file": "/lecture/a.mp4", "start": "0/1", "end": "2/1", "ready": true }],
        "texts": [],
    });
    match (method, params["name"].as_str()) {
        ("resources/read", _) => current(|state| titled(state, family)),
        (_, Some("preview")) => outcome(&played, false),
        _ => like_main(method, params),
    }
}

/// Les polices du poste et la première de [`FAMILIES`] qu'il porte, lues
/// une fois.
pub(super) fn chosen() -> &'static (Arc<FontIndex>, Option<&'static str>) {
    static CHOSEN: OnceLock<(Arc<FontIndex>, Option<&'static str>)> = OnceLock::new();
    CHOSEN.get_or_init(|| {
        let fonts = FontIndex::detect();
        let family = FAMILIES
            .into_iter()
            .find(|family| fonts.resolve(family).is_some());
        (Arc::new(fonts), family)
    })
}

/// Les largeurs d'écran des titres que la dernière image a posés.
pub(super) fn titles(shown: &Shown) -> Vec<f32> {
    let named = |id: TextureId| {
        let manager = shown.harness.ctx.tex_manager();
        let meta = manager.read().meta(id).map(|meta| meta.name.clone());
        meta.as_deref() == Some(TEXTURE)
    };
    let shapes = &shown.harness.output().shapes;
    let width = |clipped: &ClippedShape| match &clipped.shape {
        Shape::Mesh(mesh) if named(mesh.texture_id) => Some(mesh.calc_bounds().width()),
        _ => None,
    };
    shapes.iter().filter_map(width).collect()
}

/// La fenêtre titrée, ses polices données, « Ouverture » choisi et la
/// lecture partie ; `None` sans la famille sur le poste.
fn rolling() -> Result<Option<Shown>, Box<dyn std::error::Error>> {
    let (fonts, Some(_)) = chosen() else {
        return Ok(None);
    };
    let fonts = Arc::clone(fonts);
    let mut shown = Shown::framed(Bench::sharing(Answers::Each(lettering))?, WIDE);
    shown.until_shown("Ouverture")?;
    if let Some(window) = shown.harness.state_mut() {
        window.draw_titles(fonts);
    }
    choose(&mut shown, "Ouverture")?;
    shown.harness.key_press(Key::Space);
    ticked(&mut shown, |shown| still(shown).is_some())?;
    Ok(Some(shown))
}

/// LE CRITÈRE 1 : pendant la lecture, le titre est posé par le moniteur ;
/// une lettre tapée dans son champ l'élargit à l'image suivante, sans
/// qu'aucune lecture ne soit redemandée.
///
/// Les mutations qu'elle tue : dans `monitor/titles.rs`, aucun titre posé
/// sur l'image de la lecture ; dans `inspector/sheet.rs`, le texte tapé
/// qui n'arrive pas au moniteur avant d'être validé.
#[test]
fn a_letter_typed_during_playback_shows_on_the_next_frame() -> TestResult {
    let Some(mut shown) = rolling()? else {
        return Ok(());
    };
    shown.harness.step();
    let before = titles(&shown);
    assert_eq!(before.len(), 1, "un titre posé : {before:?}");
    let asked = super::playing::asked(&shown);
    shown.harness.get_by_label("Texte").click();
    shown.harness.step();
    shown.harness.get_by_label("Texte").type_text("WW");
    shown.harness.step();
    let after = titles(&shown);
    assert_eq!(after.len(), 1, "un titre posé : {after:?}");
    assert!(after[0] > before[0], "{after:?} après {before:?}");
    assert_eq!(
        super::playing::asked(&shown),
        asked,
        "aucune lecture redemandée"
    );
    Ok(())
}
