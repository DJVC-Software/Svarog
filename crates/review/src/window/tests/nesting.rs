//! Imbriquer et désimbriquer depuis la fenêtre (SV-525) : Ctrl+G et
//! Ctrl+Maj+G, le menu du clic droit, chacun un seul `timeline_edit`.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan1
//! (clip 6, média 0) et plan2 (clip 7, média 1). Le bouchon fait, à la
//! demande, du média 1 un bloc imbriqué nommé « Bloc 1 ».

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use std::num::NonZeroU32;
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaRef, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

use super::mouse::{accepts, edits, quiet};
use super::selection::{click, from_menu, key, shown};
use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_MEDIA, outcome};
use crate::client::tests::stub::Reply;

/// Ctrl+Maj+G.
const ALL: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// [`accepts`], le média 1 étant un bloc imbriqué prêt, dont le contenu
/// est trois secondes de plan1.
pub(super) fn blocked(method: &str, params: &Value) -> Reply {
    let content = content().unwrap_or_default();
    nested(
        method,
        params,
        &json!({ "name": "Bloc 1", "state": "ready", "content": content }),
    )
}

/// [`accepts`], le média 1 étant un bloc qui se pré-rend.
fn rendering(method: &str, params: &Value) -> Reply {
    nested(
        method,
        params,
        &json!({ "name": "Bloc 1", "state": "rendering" }),
    )
}

/// [`accepts`], le média 1 étant un bloc qui se pré-rend et dit sa part
/// rendue.
fn progressing(method: &str, params: &Value) -> Reply {
    let line = json!({ "name": "Bloc 1", "state": "rendering", "progress": 0.42 });
    nested(method, params, &line)
}

/// [`accepts`], le média 1 étant un bloc imbriqué que `line` décrit.
fn nested(method: &str, params: &Value, line: &Value) -> Reply {
    if params["name"] != "media_list" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_MEDIA) else {
        return Reply::Error;
    };
    if let Some(rows) = page["media"].as_array_mut() {
        for row in rows.iter_mut().filter(|row| row["id"] == "1") {
            row["file_name"] = json!("Bloc 1");
            row["nested"] = line.clone();
        }
    }
    outcome(&page, false)
}

/// Le contenu du bloc, tel que le fichier de projet l'écrit : une piste
/// vidéo, trois secondes de plan1 (média 0) à zéro.
fn content() -> Result<Value, Box<dyn std::error::Error>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1280, 720))?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let mut ids = IdGen::new();
    let duration = Timecode::new(4, 1)?;
    let media = MediaRef {
        id: ids.fresh()?,
        duration,
        has_video: true,
        audio_channels: 0,
        frame_rate: Some(FrameRate::FPS_25),
    };
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(3, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    timeline.add_clip(track, clip)?;
    Ok(json!({ "tracks": timeline.tracks() }))
}

/// La scène où plan2 est un bloc imbriqué.
pub(super) fn with_block() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = shown(blocked)?;
    shown.until_shown("Bloc 1")?;
    Ok(shown)
}

/// LE CRITÈRE : plan1 et plan2 choisis, Ctrl+G les imbrique d'un seul
/// `nest`.
///
/// La mutation qu'elle tue, dans `window/grip/keyed.rs` : Ctrl+G lu sous
/// Ctrl+Maj+G, qui désimbriquerait au lieu d'imbriquer.
#[test]
fn command_g_nests_the_selection_in_one_call() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    click(&mut shown, "plan2.mp4", Modifiers::SHIFT);
    key(&mut shown, Modifiers::COMMAND, Key::G)?;
    let nest = json!({ "op": "nest", "clip_ids": ["6", "7"] });
    assert_eq!(edits(&shown), [nest]);
    Ok(())
}

/// LE CRITÈRE : le bloc choisi, Ctrl+Maj+G le désimbrique d'un seul
/// `unnest`.
///
/// La mutation qu'elle tue, dans `domain/edit/nesting.rs` : un bloc que la
/// fenêtre ne reconnaît pas à son média.
#[test]
fn command_shift_g_unnests_the_chosen_block() -> TestResult {
    let mut shown = with_block()?;
    click(&mut shown, "Bloc 1", Modifiers::NONE);
    key(&mut shown, ALL, Key::G)?;
    let unnest = json!({ "op": "unnest", "clip_id": "7" });
    assert_eq!(edits(&shown), [unnest]);
    Ok(())
}

/// LE CRITÈRE : Ctrl+Maj+G sur un clip ordinaire n'écrit rien.
///
/// La mutation qu'elle tue : `Edit::unnest` qui part sur tout clip, et
/// que le serveur refuserait.
#[test]
fn an_ordinary_clip_is_not_unnested() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    shown.harness.key_press_modifiers(ALL, Key::G);
    shown.harness.step();
    assert!(quiet(&shown), "un appel est parti");
    assert!(edits(&shown).is_empty());
    Ok(())
}

/// LE CRITÈRE : sur un bloc, le menu du clic droit dit « Désimbriquer le
/// bloc » à la place d'« Imbriquer », et le désimbrique.
///
/// La mutation qu'elle tue, dans `window/grip/menu.rs` : l'entrée qui ne
/// se change pas sur un bloc.
#[test]
fn the_right_click_menu_unnests_a_block() -> TestResult {
    let mut shown = with_block()?;
    from_menu(&mut shown, "Bloc 1", "Désimbriquer le bloc Ctrl+Maj+G")?;
    let unnest = json!({ "op": "unnest", "clip_id": "7" });
    assert_eq!(edits(&shown), [unnest]);
    Ok(())
}

/// LE CRITÈRE : un bloc dont le pré-rendu tourne le dit sur son pavé ;
/// prêt, il ne dit plus rien.
///
/// La mutation qu'elle tue, dans `window/stacked.rs` : le voile posé sur
/// un bloc prêt, ou oublié sur un bloc qui se pré-rend.
#[test]
fn a_block_being_rendered_says_so_on_its_tile() -> TestResult {
    let mut shown = shown(rendering)?;
    shown.until_shown("Bloc 1")?;
    assert!(shown.harness.query_by_label("pré-rendu…").is_some());
    let shown = with_block()?;
    assert!(shown.harness.query_by_label("pré-rendu…").is_none());
    Ok(())
}

/// LE CRITÈRE : un bloc qui se pré-rend dit sur son pavé la part rendue
/// que le serveur connaît.
///
/// La mutation qu'elle tue, dans `window/stacked.rs` : la part lue mais
/// tue, « pré-rendu… » à sa place.
#[test]
fn a_block_being_rendered_shows_its_progress() -> TestResult {
    let mut shown = shown(progressing)?;
    shown.until_shown("Bloc 1")?;
    assert!(shown.harness.query_by_label("pré-rendu 42 %").is_some());
    Ok(())
}

/// Deux clics sur le clip `label`, le pointeur resté là.
fn double_click(shown: &mut Shown, label: &str) {
    for _ in 0..2 {
        shown.harness.get_by_label(label).click();
        shown.harness.step();
    }
    shown.harness.run_steps(3);
}

/// LE CRITÈRE : un double-clic sur le bloc l'ouvre : le fil d'Ariane dit
/// « Projet › Bloc 1 », la timeline montre son contenu, et « Projet »
/// ramène au projet.
///
/// La mutation qu'elle tue, dans `window/grip/touch.rs` : le double-clic
/// qui ne rouvre que l'inspecteur.
#[test]
fn a_double_click_opens_the_block_and_the_crumb_brings_the_project_back() -> TestResult {
    let mut shown = with_block()?;
    double_click(&mut shown, "Bloc 1");
    shown.until_shown("Projet")?;
    assert!(
        shown.harness.query_by_label("plan1.mp4").is_some(),
        "le contenu du bloc"
    );
    assert!(
        shown.harness.query_by_label("voix.wav").is_none(),
        "le projet est caché"
    );
    shown.harness.get_by_label("Projet").click();
    shown.harness.run_steps(3);
    assert!(shown.harness.query_by_label("Projet").is_none());
    assert!(
        shown.harness.query_by_label("voix.wav").is_some(),
        "le projet revient"
    );
    Ok(())
}

/// LE CRITÈRE : un geste fait dans le bloc ouvert part en un seul lot qui
/// écrit son contenu (`batch {block}`).
///
/// La mutation qu'elle tue, dans `window/inside.rs` : l'écriture partie
/// sur la timeline du projet, où le clip n'existe pas.
#[test]
fn a_gesture_in_the_open_block_writes_its_content() -> TestResult {
    let mut shown = with_block()?;
    double_click(&mut shown, "Bloc 1");
    shown.until_shown("Projet")?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::NONE, Key::Delete)?;
    let written = edits(&shown);
    let [edit] = written.as_slice() else {
        return Err(format!("un seul timeline_edit attendu : {written:?}").into());
    };
    assert_eq!(edit["op"], "batch", "{edit}");
    assert_eq!(edit["block"], "1", "{edit}");
    assert_eq!(edit["ops"].as_array().map(Vec::len), Some(1), "{edit}");
    Ok(())
}
