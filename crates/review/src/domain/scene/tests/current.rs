//! La scène que la ressource du projet donne (`scene/current.rs`), jugée
//! contre celle que la page de `timeline_inspect` et le catalogue de
//! `media_list` font du même projet : deux décodeurs que rien ne partage,
//! l'un de la forme du fichier de projet, l'autre de la forme des outils.
//! Ce que la page fait, les épreuves de `tests.rs` et de `grips.rs` le
//! jugent à la main.
//!
//! Chaque ressource est relevée sur un vrai `svarog-mcp --http`, dans la
//! session où sa page et son catalogue l'ont été. Celle du projet de test
//! l'est sur un projet monté comme celui de `test-100.json` : sa page y
//! est celle-ci au rang d'historique près, que `test-100.json`, relevé
//! avant SV-269, ne porte pas, et son catalogue `test-media.json` à
//! l'octet.

use super::*;

/// `resources/read` de `svarog://project/current` sur le projet de
/// `test-100.json` : le texte de son seul contenu, mis en forme.
const TEST_CURRENT: &str = include_str!("test-current.json");
/// Le projet de test annoté : des titres sur une piste `Titres`, un
/// marqueur à 1,5 s et un autre à 12 s, au-delà de la timeline, plan1 lié
/// à la voix, la piste `Voix` verrouillée. Sa page, puis sa ressource ; son
/// catalogue est celui du projet de test. Le style, l'ancre et la position
/// des titres ont été ajoutés à la page à la main, tels que SV-423 les
/// écrit, depuis ceux que porte la ressource.
const ANNOTE_100: &str = include_str!("annote-100.json");
const ANNOTE_CURRENT: &str = include_str!("annote-current.json");

/// La scène que la ressource `current` donne.
fn decoded(current: &str) -> Result<Scene, Box<dyn StdError>> {
    Ok(serde_json::from_str::<Current>(current)?.into())
}

/// La scène que la page `page` et le catalogue du projet de test font.
fn assembled(page: Value) -> Result<Scene, Box<dyn StdError>> {
    let page = serde_json::from_value(page)?;
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Scene::assemble(vec![page], vec![media])?)
}

/// `page`, au rang d'historique que la ressource `current` porte : celui
/// que `test-100.json`, relevé avant SV-269, ne porte pas.
fn ranked(mut page: Value, current: &str) -> Result<Value, Box<dyn StdError>> {
    let current: Value = serde_json::from_str(current)?;
    for field in [
        "history_position",
        "redo_position",
        "next_undo",
        "next_redo",
    ] {
        page[field] = current[field].clone();
    }
    Ok(page)
}

/// La mutation qu'il tue, dans `scene/current.rs` : un clip libellé par
/// l'identifiant de son média quand le catalogue le nomme.
#[test]
fn the_resource_of_the_test_project_makes_the_scene_of_its_page() -> TestResult {
    let page = ranked(serde_json::from_str(TEST_100)?, TEST_CURRENT)?;
    assert_eq!(decoded(TEST_CURRENT)?, assembled(page)?);
    Ok(())
}

/// Calques, marqueurs, lien et verrou : ce que le projet de test ne porte
/// pas.
///
/// Les mutations qu'il tue, dans `scene/current.rs` : le groupe de liens
/// d'un clip perdu ; les calques laissés hors de leur piste.
#[test]
fn the_resource_of_an_annotated_project_makes_the_scene_of_its_page() -> TestResult {
    let page = serde_json::from_str(ANNOTE_100)?;
    assert_eq!(decoded(ANNOTE_CURRENT)?, assembled(page)?);
    Ok(())
}

/// Un projet ouvert malgré ses violations : le serveur le sert, plan3
/// avancé en 5 s sous la fin de plan2, et le fondu de sa coupe d'entrée
/// sans plus de coupe. La ressource le donne tel quel, comme sa page.
/// Retouchés de même à la main, la ressource et la page relevées sur le
/// projet de test : le serveur rend ces deux formes sur un tel projet
/// (Écarts de SV-276).
///
/// La mutation qu'il tue, dans `scene/current.rs` : la timeline relue
/// avec ses règles, et le projet n'est plus montré.
#[test]
fn a_project_open_despite_an_overlap_is_drawn_overlapping() -> TestResult {
    let mut current: Value = serde_json::from_str(TEST_CURRENT)?;
    current["timeline"]["tracks"][0]["clips"][2]["position"] = "5/1".into();
    let mut page: Value = serde_json::from_str(TEST_100)?;
    page["clips"][2]["position"] = "5/1".into();
    let scene = decoded(&current.to_string())?;
    assert_eq!(scene, assembled(ranked(page, TEST_CURRENT)?)?);
    let video = scene.lanes().first().ok_or("aucune piste")?;
    assert_eq!(
        blocks(&video.clips),
        [
            "plan1.mp4 [0/1, 3/1)",
            "plan2.mp4 [3/1, 6/1)",
            "plan3.mp4 [5/1, 8/1)"
        ]
    );
    Ok(())
}

/// Les sources de chaque clip de `scene`, par piste puis par début.
fn sources(scene: &Scene) -> Vec<Option<TimeRange>> {
    let clips = scene.lanes().iter().flat_map(|lane| lane.clips.items());
    clips.map(|clip| clip.source).collect()
}

/// Plan3 glissé dans son média, lu depuis 1 s au lieu de 1/2 s : sa page
/// et la ressource, retouchées de même à la main, le lisent de 1 s à 4 s,
/// les autres plans de 1/2 s à 7/2 s, la voix de zéro à 10 s.
///
/// Les mutations qu'il tue : la source jamais lue de la ressource
/// (`scene/current.rs`), ou lue de la page par sa fin plutôt que par sa
/// durée (`scene/page.rs`) ; la source d'un clip donnée à un autre.
#[test]
fn a_slipped_clip_reads_its_source_from_its_page_and_from_the_resource() -> TestResult {
    let mut current: Value = serde_json::from_str(TEST_CURRENT)?;
    current["timeline"]["tracks"][0]["clips"][2]["source"]["start"] = "1/1".into();
    let mut page: Value = serde_json::from_str(TEST_100)?;
    page["clips"][2]["source"]["start"] = "1/1".into();
    page["clips"][2]["source"]["end"] = "4/1".into();
    let range = |start: (i64, u32), duration: (i64, u32)| {
        let start = Timecode::new(start.0, start.1)?;
        TimeRange::new(start, Timecode::new(duration.0, duration.1)?).map(Some)
    };
    let expected = [
        range((1, 2), (3, 1))?,
        range((1, 2), (3, 1))?,
        range((1, 1), (3, 1))?,
        range((0, 1), (10, 1))?,
    ];
    assert_eq!(sources(&decoded(&current.to_string())?), expected);
    assert_eq!(sources(&assembled(page)?), expected);
    Ok(())
}
