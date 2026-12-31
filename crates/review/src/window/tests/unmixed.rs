//! La carte Son du panneau d'export (SV-484) : « Sans musique » coupe la
//! musique reconnue, ou les pistes cochées, et « Pistes séparées » part
//! avec le lancement ; les fichiers que la réponse liste se montrent une
//! fois le rendu fini.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::export::{calls, click, file, opened, ticked};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::exporting::{RENDER, done, exporting, page};
use crate::client::tests::stub::Reply;

/// La piste séparée que le bouchon dit écrire.
const STEM: &str = "/tmp/Rendus/export.stem.voix.wav";

/// L'export de l'épreuve, dont la piste Voix baisse sous l'image : une
/// musique, pour le contrôle du mix comme pour la carte.
fn music(method: &str, params: &Value) -> Reply {
    answered(true, method, params)
}

/// L'export de l'épreuve, sans musique.
fn voice(method: &str, params: &Value) -> Reply {
    answered(false, method, params)
}

/// L'export de l'épreuve, la piste Voix sous l'image si `ducked`, qui
/// liste une piste séparée au lancement et finit au premier suivi.
fn answered(ducked: bool, method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        ("tools/call", Some("timeline_inspect")) if ducked => {
            let mut page: Value = serde_json::from_str(TEST_100).unwrap_or_default();
            page["tracks"][1]["duck"] = json!({ "under": "4", "depth": 9 });
            outcome(&page, false)
        }
        (_, Some("render_start")) => {
            let stems = json!([{ "track_id": "5", "name": "Voix", "output": STEM }]);
            outcome(&json!({ "render_id": RENDER, "stems": stems }), false)
        }
        (_, Some("render_status")) => page(&done()),
        _ => exporting(method, params),
    }
}

/// Une case de la carte, cochée.
fn ticks(shown: &mut Shown, label: &str) {
    shown
        .harness
        .get_by_role_and_label(Role::CheckBox, label)
        .click();
    shown.harness.step();
}

/// Une piste qui baisse sous une autre est une musique, coupée d'office.
///
/// La mutation qu'elle tue, dans `window/export/sound.rs` : la musique
/// jamais reconnue, la case sans effet.
#[test]
fn without_music_cuts_the_music_track_and_leaves_the_project_alone() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, music)?;
    let file = file();
    opened(&mut shown, file.to_str().ok_or("chemin hors UTF-8")?)?;
    ticks(&mut shown, "Sans musique");
    assert!(shown.shows("Coupées : Voix"), "{:?}", shown.harness.root());
    click(&mut shown, "Lancer");
    ticked(&mut shown, |shown| !calls(shown, "render_start").is_empty())?;
    let order = json!({ "output": file.to_str(), "preset": "brouillon", "mute": ["5"] });
    assert_eq!(calls(&shown, "render_start"), [order]);
    assert!(
        calls(&shown, "timeline_edit").is_empty(),
        "le projet n'est pas touché"
    );
    Ok(())
}

/// Sans musique reconnue, les pistes se choisissent ; les pistes séparées
/// partent, et leurs fichiers se montrent au rendu fini.
#[test]
fn chosen_tracks_and_stems_leave_with_the_launch_and_the_stems_are_shown() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, voice)?;
    let file = file();
    opened(&mut shown, file.to_str().ok_or("chemin hors UTF-8")?)?;
    ticks(&mut shown, "Sans musique");
    assert!(shown.shows("Aucune piste de musique reconnue : choisis les pistes à couper."));
    click(&mut shown, "Choisis les pistes à couper");
    ticks(&mut shown, "Voix");
    ticks(&mut shown, "Pistes séparées");
    click(&mut shown, "Lancer");
    ticked(&mut shown, |shown| shown.shows("export.stem.voix.wav"))?;
    let order = json!({
        "output": file.to_str(), "preset": "brouillon", "mute": ["5"], "stems": true,
    });
    assert_eq!(calls(&shown, "render_start"), [order]);
    Ok(())
}
