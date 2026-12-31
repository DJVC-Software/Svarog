//! Ce que la scène porte du projet à côté de ses pistes (SV-349,
//! `scene/facts.rs`), lu de la page et du catalogue d'une lecture par
//! pages, et de la ressource du projet, avec la vitesse d'un clip que
//! l'inspecteur change (SV-364) : chaque attendu est écrit à la
//! main depuis les relevés, jamais lu de la scène qui les décode.

use serde_json::json;

use super::*;

/// La ressource relevée sur le projet de `test-100.json`.
const TEST_CURRENT: &str = include_str!("test-current.json");

/// La scène d'une page de `timeline_inspect`, retouchée par `edit`, et du
/// catalogue du projet de test.
fn paged(edit: impl FnOnce(&mut Value)) -> Result<Scene, Box<dyn StdError>> {
    let mut page: Value = serde_json::from_str(TEST_100)?;
    edit(&mut page);
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Scene::assemble(
        vec![serde_json::from_value(page)?],
        vec![media],
    )?)
}

/// La scène de la ressource du projet de test, retouchée par `edit`.
fn current(edit: impl FnOnce(&mut Value)) -> Result<Scene, Box<dyn StdError>> {
    let mut current: Value = serde_json::from_str(TEST_CURRENT)?;
    edit(&mut current);
    Ok(serde_json::from_value::<Current>(current)?.into())
}

/// La durée de chaque média du catalogue, à l'horloge.
fn durations(scene: &Scene) -> Vec<String> {
    let media = &scene.facts().media;
    media
        .iter()
        .map(|medium| medium.duration.to_string())
        .collect()
}

/// Les mutations qu'elle tue, dans `scene.rs` : la durée d'un média ou la
/// résolution de la première page perdues en route.
#[test]
fn a_page_gives_the_frame_of_the_project_and_the_duration_of_each_medium() -> TestResult {
    let scene = paged(|_| {})?;
    let facts = scene.facts();
    assert_eq!(
        (facts.resolution.width, facts.resolution.height),
        (1920, 1080)
    );
    let four = "00:00:04.000";
    assert_eq!(durations(&scene), [four, four, four, "00:00:10.000"]);
    Ok(())
}

/// Le rang de la page nomme ce qu'une annulation défait ; rien à refaire.
///
/// La mutation qu'elle tue, dans `scene/page/rank.rs` : l'historique rendu
/// vide quel que soit le rang.
#[test]
fn the_rank_of_a_page_names_what_annuler_and_retablir_would_do() -> TestResult {
    let scene = paged(|page| {
        page["history_position"] = json!(3);
        page["redo_position"] = json!(1);
        page["next_undo"] = json!("move");
        page["next_redo"] = json!("trim");
    })?;
    let history = &scene.facts().history;
    assert_eq!(history.undo.as_deref(), Some("move"));
    assert_eq!(history.redo.as_deref(), Some("trim"));
    Ok(())
}

/// La ressource dit le même cadre et les mêmes durées que la page, et son
/// propre rang : l'agent a écrit le projet, et `set_transition` est la
/// dernière opération de son historique (`test-current.json`).
///
/// La mutation qu'elle tue, dans `scene/current.rs` : le rang de la
/// ressource jamais lu.
#[test]
fn the_resource_gives_the_same_frame_and_durations_and_its_own_history() -> TestResult {
    let scene = current(|_| {})?;
    let facts = scene.facts();
    assert_eq!(
        (facts.resolution.width, facts.resolution.height),
        (1920, 1080)
    );
    assert_eq!(durations(&scene), durations(&paged(|_| {})?));
    assert_eq!(facts.history.undo.as_deref(), Some("set_transition"));
    assert_eq!(facts.history.redo, None);
    Ok(())
}

/// Une piste muette se lit muette de sa page comme de la ressource, et
/// seule elle.
///
/// Les mutations qu'elle tue : le drapeau pris du verrou (`scene/bins.rs`,
/// `scene/current.rs`).
#[test]
fn a_muted_track_reads_muted_from_its_page_and_from_the_resource() -> TestResult {
    let paged = paged(|page| page["tracks"][1]["muted"] = json!(true))?;
    let current = current(|current| current["timeline"]["tracks"][1]["muted"] = json!(true))?;
    for scene in [paged, current] {
        let muted: Vec<bool> = scene.lanes().iter().map(|lane| lane.muted).collect();
        assert_eq!(muted, [false, true]);
    }
    Ok(())
}

/// Le premier clip lu à vitesse double dans une page et dans la ressource
/// : la scène le dit de lui seul, les autres à leur vitesse.
///
/// La mutation qu'elle tue : la vitesse posée à `1/1` au lieu d'être lue
/// (`scene/bins.rs`, `scene/current.rs`).
#[test]
fn a_clip_at_double_speed_reads_its_speed_from_its_page_and_from_the_resource() -> TestResult {
    let paged = paged(|page| page["clips"][0]["speed"] = json!("2/1"))?;
    let current = current(|current| {
        current["timeline"]["tracks"][0]["clips"][0]["speed"] = json!("2/1");
    })?;
    for scene in [paged, current] {
        let speeds: Vec<String> = scene
            .lanes()
            .iter()
            .flat_map(|lane| lane.clips.items())
            .map(|block| format!("{:?}", block.speed))
            .collect();
        assert_eq!(speeds, ["Some(2/1)", "Some(1/1)", "Some(1/1)", "Some(1/1)"]);
    }
    Ok(())
}
