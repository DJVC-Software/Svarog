//! L'écran de montage autour de la timeline (SV-349), sur la fenêtre
//! attachée au bouchon : la barre du projet, ses boutons d'historique, les
//! médias et l'inspecteur.
//!
//! Le projet est celui de la vidéo de test (`bench::TEST_100`), en
//! 1920 × 1080 à 24 i/s ; son catalogue (`test-media.json`) porte plan1,
//! plan2 et plan3 de 4 s, médias 0 à 2, et voix.wav de 10 s, média 3. Un
//! média se nomme comme ses clips : le nœud le plus à gauche est sa ligne
//! dans la liste, le plus à droite un clip sur la timeline.

use egui_kittest::Node;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{asked, quiet};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;

/// Les arguments de chaque appel de `tool` que le bouchon a reçu.
pub(super) fn calls(shown: &Shown, tool: &str) -> Vec<Value> {
    let record = shown.stub.record();
    let named = |(_, params): &&(String, Value)| params["name"] == tool;
    let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
    record
        .requests
        .iter()
        .filter(named)
        .map(arguments)
        .collect()
}

/// Le nœud `label` le plus à gauche (`left`) ou le plus à droite.
fn extreme<'s>(shown: &'s Shown, label: &'s str, left: bool) -> Result<Node<'s>, String> {
    let nodes = shown.harness.query_all_by_label(label);
    let x = |node: &Node<'_>| node.rect().left();
    let found = if left {
        nodes.min_by(|a, b| x(a).total_cmp(&x(b)))
    } else {
        nodes.max_by(|a, b| x(a).total_cmp(&x(b)))
    };
    found.ok_or_else(|| format!("« {label} » absent"))
}

/// La description de voix.wav, telle que `media_info` l'écrit.
fn probed(method: &str, params: &Value) -> Reply {
    let info = json!({
        "file_name": "voix.wav",
        "info": {
            "container": "wav",
            "duration": "10/1",
            "duration_display": "00:00:10.000",
            "streams": [{
                "kind": "audio", "codec": "pcm_s16le", "sample_rate": 48_000,
                "channels": 1, "layout": "mono", "language": null,
            }],
        },
        "has_proxy": false,
        "thumbnail": "absent",
    });
    match params["name"].as_str() {
        Some("media_info") => outcome(&info, false),
        _ => like_main(method, params),
    }
}

/// Le projet de test, dont l'historique nomme `next_undo` et `next_redo`.
pub(super) fn ranked(method: &str, params: &Value, rank: &Value) -> Reply {
    let walked = json!({
        "history_position": 0, "redo_position": 1,
        "duration": "11/1", "duration_display": "00:00:11.000",
    });
    match params["name"].as_str() {
        Some("timeline_inspect") => served(|page| {
            if let (Some(page), Some(rank)) = (page.as_object_mut(), rank.as_object()) {
                page.extend(rank.clone());
            }
        }),
        Some("timeline_undo" | "timeline_redo") => outcome(&walked, false),
        _ => like_main(method, params),
    }
}

/// Un clic sur `label`, puis la réponse de l'écriture qu'il fait partir.
fn press(shown: &mut Shown, label: &str) -> TestResult {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
    shown.until_answered()
}

/// Le critère de la barre : son cadre, sa cadence et sa durée, lus de la
/// scène ; et l'écran étroit ne garde que la barre et la timeline.
///
/// Les mutations qu'elle tue, dans `window/bar.rs` et `window.rs` : les
/// données du projet jamais montrées ; les panneaux montrés sur un écran
/// étroit.
#[test]
fn a_narrow_window_shows_the_project_bar_and_the_timeline_only() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, like_main)?;
    shown.until_shown("voix.wav")?;
    for label in ["1920 × 1080", "24 i/s", "00:00:11.000"] {
        assert!(shown.shows(label), "{label} : {:?}", shown.harness.root());
    }
    for label in ["Médias", "Inspecteur"] {
        assert!(!shown.shows(label), "{label} : {:?}", shown.harness.root());
    }
    Ok(())
}

/// Le critère des médias : une ligne par média du catalogue, son nom, sa
/// nature lue à l'extension (SV-410) et sa durée, sans un appel de plus
/// que la lecture de la scène.
///
/// La mutation qu'elle tue, dans `window/library.rs` : la durée d'un média
/// jamais montrée.
#[test]
fn a_wide_window_lists_each_medium_with_its_duration() -> TestResult {
    let mut shown = Shown::wide(like_main)?;
    shown.until_shown("Médias")?;
    let four = shown.harness.query_all_by_label("vidéo · 00:00:04.000");
    assert_eq!(four.count(), 3);
    assert!(shown.shows("son · 00:00:10.000"));
    assert!(extreme(&shown, "voix.wav", true)?.rect().left() < 300.0);
    assert_eq!(calls(&shown, "media_list").len(), 1);
    Ok(())
}

/// Le critère : choisir un média appelle `media_info` une fois et montre
/// ses flux ; le choisir de nouveau ne redemande rien.
///
/// Les mutations qu'elle tue, dans `window/library.rs` et `window.rs` : la
/// description demandée à chaque image du clic, ou de nouveau pour le
/// média déjà choisi ; le flux jamais montré.
#[test]
fn choosing_a_medium_asks_media_info_once_and_shows_its_streams() -> TestResult {
    let mut shown = Shown::wide(probed)?;
    shown.until_shown("Médias")?;
    extreme(&shown, "voix.wav", true)?.click();
    shown.until_shown("Conteneur")?;
    assert!(shown.shows("pcm_s16le · 48000 Hz · 1 canal"));
    assert_eq!(calls(&shown, "media_info"), [json!({ "media_id": "3" })]);
    let before = asked(&shown);
    extreme(&shown, "voix.wav", true)?.click();
    shown.harness.step();
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(asked(&shown), before);
    Ok(())
}

/// Le critère : « Annuler » envoie un seul `timeline_undo`, sans argument,
/// quand l'historique lu nomme une opération à défaire.
///
/// La mutation qu'elle tue, dans `window/bar.rs` : « Annuler » qui envoie
/// le rétablissement.
#[test]
fn annuler_sends_one_timeline_undo_when_the_history_names_an_operation() -> TestResult {
    fn undoable(method: &str, params: &Value) -> Reply {
        ranked(
            method,
            params,
            &json!({ "history_position": 1, "next_undo": "move" }),
        )
    }
    let mut shown = Shown::new(Mode::Serve, undoable)?;
    shown.until_shown("voix.wav")?;
    press(&mut shown, "Annuler")?;
    assert_eq!(calls(&shown, "timeline_undo"), [json!({})]);
    assert_eq!(calls(&shown, "timeline_redo"), Vec::<Value>::new());
    Ok(())
}

/// Le critère : « Rétablir » envoie un seul `timeline_redo` quand
/// l'historique lu nomme une opération à refaire.
///
/// La mutation qu'elle tue, dans `window/bar.rs` : « Rétablir » actif
/// selon le côté qui défait.
#[test]
fn retablir_sends_one_timeline_redo_when_the_history_names_an_operation() -> TestResult {
    fn redoable(method: &str, params: &Value) -> Reply {
        ranked(
            method,
            params,
            &json!({ "redo_position": 1, "next_redo": "move" }),
        )
    }
    let mut shown = Shown::new(Mode::Serve, redoable)?;
    shown.until_shown("voix.wav")?;
    press(&mut shown, "Rétablir")?;
    assert_eq!(calls(&shown, "timeline_redo"), [json!({})]);
    Ok(())
}

/// Le critère : sur un historique vide, « Annuler » et « Rétablir »
/// n'envoient rien.
///
/// La mutation qu'elle tue, dans `window/bar.rs` : les deux boutons
/// toujours actifs.
#[test]
fn an_empty_history_leaves_annuler_and_retablir_sending_nothing() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, like_main)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    for label in ["Annuler", "Rétablir"] {
        shown.harness.get_by_label(label).click();
        shown.harness.step();
    }
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(asked(&shown), before);
    Ok(())
}

/// Le critère de l'inspecteur : du clip choisi sur la timeline, son
/// média, sa piste, sa place et sa source, tels que la page les porte —
/// plan2 sur V1 de 3 s à 6 s, lu de 0,5 s à 3,5 s de son média.
///
/// Les mutations qu'elle tue, dans `window/inspector.rs` : la fin montrée
/// pour le début ; la source jamais montrée ; le clip cherché ailleurs que
/// dans la scène.
#[test]
fn the_inspector_shows_the_clip_chosen_on_the_timeline() -> TestResult {
    let mut shown = Shown::wide(like_main)?;
    shown.until_shown("Médias")?;
    extreme(&shown, "plan2.mp4", false)?.click();
    shown.harness.step();
    shown.harness.step();
    for label in [
        "Début",
        "00:00:06.000",
        "00:00:00.500 – 00:00:03.500",
        "aucun",
    ] {
        assert!(shown.shows(label), "{label} : {:?}", shown.harness.root());
    }
    let plan2 = shown.harness.query_all_by_label("plan2.mp4").count();
    assert_eq!(
        plan2, 3,
        "la ligne du média, le clip, et l'en-tête de l'inspecteur"
    );
    Ok(())
}
