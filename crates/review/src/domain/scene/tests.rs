//! La scène éprouvée sur des réponses réelles du serveur, recopiées telles
//! que le fil les porte (`tests/*.json`) :
//!
//! - `test-100.json` et `test-media.json` : `timeline_inspect { limit: 100 }`
//!   et `media_list` sur le projet de la vidéo de test — trois plans de 3 s,
//!   deux fondus en 3 s et 6 s, une voix de 1 s à 11 s —, relevés par le
//!   banc du juge de SV-242 ;
//! - `test-2.json` : les trois pages de `timeline_inspect { limit: 2 }` sur
//!   une copie du même projet ;
//! - `riche-100.json` : `timeline_inspect { limit: 100 }` sur
//!   `fixtures::with_text_layers()` et un marqueur, dont le catalogue de
//!   médias est vide ;
//! - `test-current.json`, `annote-100.json` et `annote-current.json` : la
//!   ressource du projet de test, puis la page et la ressource du même
//!   projet annoté, que `current.rs` juge contre leurs pages.
//!
//! Les pages de `timeline_inspect`, relevées avant SV-268, en portent les
//! sept champs, ajoutés aux valeurs que le serveur rend sur ces projets :
//! la cadence (`24/1` pour la vidéo de test, `25/1` pour la fixture) et
//! la résolution 1080p ; des pistes ni muettes ni verrouillées ; des clips
//! actifs, à `1/1`, liés à rien. La scène en lit la cadence, le verrou, le
//! lien et la source d'un clip (`grips.rs`, `current.rs`), et ignore le
//! reste. Les curseurs restent ceux du
//! relevé : opaques, la fenêtre les recopie sans les lire.
//!
//! Chaque attendu est écrit à la main depuis ces réponses, jamais tiré du
//! code qu'il éprouve.

mod current;
mod facts;
mod grips;
mod window;

use std::error::Error as StdError;

use serde_json::Value;
use svarog_timeline::{MarkerColor, TimeRange, Timecode, TrackKind};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

const TEST_100: &str = include_str!("tests/test-100.json");
const TEST_2: &str = include_str!("tests/test-2.json");
const TEST_MEDIA: &str = include_str!("tests/test-media.json");
const RICHE_100: &str = include_str!("tests/riche-100.json");
/// La réponse de `media_list` sur le projet riche, relevée avec sa page.
const NO_MEDIA: &str = r#"{"media": [], "next_cursor": null}"#;

/// La scène du projet de test, lue d'une page.
pub(crate) fn test_scene() -> Result<Scene, Box<dyn StdError>> {
    let page = serde_json::from_str(TEST_100)?;
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Scene::assemble(vec![page], vec![media])?)
}

/// La scène riche, son marqueur « revue » en 3/2.
pub(super) fn rich_scene() -> Result<Scene, Box<dyn StdError>> {
    let page = serde_json::from_str(RICHE_100)?;
    let media = serde_json::from_str(NO_MEDIA)?;
    Ok(Scene::assemble(vec![page], vec![media])?)
}

/// Chaque pavé d'une rangée, écrit `libellé [début, fin)`.
fn blocks(row: &Row<Block>) -> Vec<String> {
    let each = |block: &Block| format!("{} {:?}", block.label, block.span);
    row.items().iter().map(each).collect()
}

/// Chaque emprise d'une rangée, écrite `[début, fin)`.
fn spans<T: Spanned>(row: &Row<T>) -> Vec<String> {
    row.items()
        .iter()
        .map(|item| format!("{:?}", item.span()))
        .collect()
}

/// La piste, sa nature et son nom.
fn named(lane: &Lane) -> (&str, TrackKind, &str) {
    (lane.track_id.0.as_str(), lane.kind, lane.name.as_str())
}

/// Les mutations qu'il tue : un clip libellé par son `media_id` quand
/// `media_list` le nomme ; un fondu posé après sa coupe au lieu d'être
/// centré sur elle ; les pistes dans l'ordre inverse du résumé.
#[test]
fn the_test_project_draws_three_shots_two_fades_and_a_voice() -> TestResult {
    let scene = test_scene()?;
    let extent = Extent {
        start: Timecode::ZERO,
        end: Timecode::new(11, 1)?,
    };
    assert_eq!(scene.extent(), extent);
    let [video, voice] = scene.lanes() else {
        return Err(format!("{} pistes", scene.lanes().len()).into());
    };
    assert_eq!(named(video), ("4", TrackKind::Video, "V1"));
    assert_eq!(
        blocks(&video.clips),
        [
            "plan1.mp4 [0/1, 3/1)",
            "plan2.mp4 [3/1, 6/1)",
            "plan3.mp4 [6/1, 9/1)"
        ]
    );
    let ids: Vec<&str> = video
        .clips
        .items()
        .iter()
        .map(|clip| clip.id.0.as_str())
        .collect();
    assert_eq!(ids, ["6", "7", "8"]);
    // Un fondu d'une demi-seconde, un quart de chaque côté de sa coupe.
    assert_eq!(spans(&video.fades), ["[11/4, 13/4)", "[23/4, 25/4)"]);
    let cuts: Vec<Timecode> = video.fades.items().iter().map(|fade| fade.at).collect();
    assert_eq!(cuts, [Timecode::new(3, 1)?, Timecode::new(6, 1)?]);
    assert_eq!(named(voice), ("5", TrackKind::Audio, "Voix"));
    assert_eq!(blocks(&voice.clips), ["voix.wav [1/1, 11/1)"]);
    assert!(voice.fades.items().is_empty(), "{:?}", voice.fades);
    for lane in scene.lanes() {
        assert!(lane.layers.items().is_empty(), "{lane:?}");
    }
    Ok(())
}

/// La mutation qu'il tue : la première page seule assemblée. Les fondus
/// n'arrivent qu'à la troisième.
#[test]
fn three_pages_of_two_assemble_into_the_scene_of_one_page() -> TestResult {
    let pages: Vec<Page> = serde_json::from_str(TEST_2)?;
    assert_eq!(pages.len(), 3);
    let media = serde_json::from_str(TEST_MEDIA)?;
    assert_eq!(Scene::assemble(pages, vec![media])?, test_scene()?);
    Ok(())
}

/// Le serveur range les marqueurs en dernier dans sa suite : sur un projet
/// de plus d'une page, ils n'arrivent qu'avec la dernière. Le marqueur du
/// projet riche est posé ici sur la troisième page du projet de test.
///
/// La mutation qu'il tue, dans `domain/scene.rs` : les marqueurs pris sur
/// la première page seulement, comme le résumé.
#[test]
fn markers_on_the_last_page_are_assembled_too() -> TestResult {
    let mut pages: Vec<Value> = serde_json::from_str(TEST_2)?;
    let riche: Value = serde_json::from_str(RICHE_100)?;
    let last = pages.last_mut().ok_or("aucune page")?;
    last["markers"] = riche["markers"].clone();
    let pages: Vec<Page> = serde_json::from_value(Value::from(pages))?;
    let media = serde_json::from_str(TEST_MEDIA)?;
    let scene = Scene::assemble(pages, vec![media])?;
    let everything = TimeRange::new(Timecode::ZERO, Timecode::new(11, 1)?)?;
    let labels: Vec<&str> = scene
        .markers(everything)
        .iter()
        .map(|pin| pin.label.as_str())
        .collect();
    assert_eq!(labels, ["revue"]);
    Ok(())
}

/// Le catalogue en deux pages de deux médias : les clips des médias de la
/// seconde se nomment eux aussi de leur fichier.
///
/// La mutation qu'il tue, dans `domain/scene.rs` : le catalogue lu sur sa
/// première page seulement, qui nomme plan3 et la voix de l'identifiant de
/// leur média.
#[test]
fn media_named_on_a_later_page_name_their_clips() -> TestResult {
    let catalog: Value = serde_json::from_str(TEST_MEDIA)?;
    let media = catalog["media"].as_array().ok_or("catalogue sans médias")?;
    let (first, second) = media.split_at(2);
    let pages = [
        serde_json::json!({ "media": first, "next_cursor": "1" }),
        serde_json::json!({ "media": second, "next_cursor": null }),
    ];
    let pages: Vec<MediaPage> = serde_json::from_value(Value::from(pages.to_vec()))?;
    let page = serde_json::from_str(TEST_100)?;
    assert_eq!(Scene::assemble(vec![page], pages)?, test_scene()?);
    Ok(())
}

/// Un calque posé de -2 s à 0, que le domaine admet, et le marqueur posé
/// à 1 200 s, sur un projet dont la durée rendue est 5 s : l'étendue va de
/// l'un à l'autre.
///
/// Les mutations qu'il tue, dans `domain/scene.rs` : l'étendue prise de
/// zéro à la durée du serveur, qui ne compte ni le calque ni le
/// marqueur ; les marqueurs oubliés ; les débuts oubliés.
#[test]
fn what_lies_before_zero_or_after_the_end_widens_the_extent() -> TestResult {
    let mut reply: Value = serde_json::from_str(RICHE_100)?;
    reply["layers"][0]["range"]["start"] = Value::from("-2/1");
    reply["markers"][0]["at"] = Value::from("1200/1");
    let page = serde_json::from_value(reply)?;
    let media = serde_json::from_str(NO_MEDIA)?;
    let scene = Scene::assemble(vec![page], vec![media])?;
    let extent = Extent {
        start: Timecode::new(-2, 1)?,
        end: Timecode::new(1_200, 1)?,
    };
    assert_eq!(scene.extent(), extent);
    Ok(())
}

/// Les mutations qu'il tue : l'une ou l'autre moitié de la vérification
/// des suites retirée — la dernière page qui en annonce une, une page
/// d'avant qui n'en annonce pas —, ou les pages de `media_list` laissées
/// sans vérification. Chacune montrerait un projet amputé, ou doublé,
/// comme entier.
#[test]
fn a_read_cut_short_is_not_a_scene() -> TestResult {
    let pages: Vec<Page> = serde_json::from_str(TEST_2)?;
    let media: MediaPage = serde_json::from_str(TEST_MEDIA)?;
    let [first, second, last] = <[Page; 3]>::try_from(pages.clone()).map_err(|_| "trois pages")?;
    let refused = [
        Scene::assemble(vec![first.clone(), second], vec![media.clone()]),
        Scene::assemble(vec![first, last.clone(), last], vec![media.clone()]),
        Scene::assemble(Vec::new(), vec![media]),
        Scene::assemble(pages, Vec::new()),
    ];
    for assembled in refused {
        assert_eq!(assembled, Err(SceneError::Incomplete));
    }
    let mut unfinished = serde_json::from_str::<Value>(TEST_MEDIA)?;
    unfinished["next_cursor"] = Value::from("2");
    let pages: Vec<Page> = serde_json::from_str(TEST_2)?;
    let assembled = Scene::assemble(pages, vec![serde_json::from_value(unfinished)?]);
    assert_eq!(assembled, Err(SceneError::Incomplete));
    Ok(())
}

/// Les mutations qu'il tue : un calque libellé autrement que par son
/// texte ; un clip dont le média n'a pas de nom laissé sans libellé au
/// lieu de l'identifiant du média ; deux teintes de marqueur échangées.
#[test]
fn layers_show_their_text_and_markers_their_label_at_their_instant() -> TestResult {
    let page = serde_json::from_str(RICHE_100)?;
    let media = serde_json::from_str(NO_MEDIA)?;
    let scene = Scene::assemble(vec![page], vec![media])?;
    let [video, titles] = scene.lanes() else {
        return Err(format!("{} pistes", scene.lanes().len()).into());
    };
    assert_eq!(named(video), ("0", TrackKind::Video, "V1"));
    assert_eq!(blocks(&video.clips), ["2 [0/1, 2/1)", "4 [2/1, 5/1)"]);
    assert_eq!(named(titles), ("5", TrackKind::Text, "Titres"));
    assert_eq!(
        blocks(&titles.layers),
        ["Titre [0/1, 2/1)", "Tiers inférieur [2/1, 5/1)"]
    );
    let everything = TimeRange::new(Timecode::ZERO, Timecode::new(5, 1)?)?;
    let pin = Pin {
        id: ItemId("8".to_owned()),
        at: Timecode::new(3, 2)?,
        label: "revue".to_owned(),
        color: MarkerColor::Orange,
    };
    assert_eq!(scene.markers(everything), [pin]);
    Ok(())
}

/// La mutation qu'il tue : l'élément écarté sans un mot.
#[test]
fn an_element_on_a_track_the_summary_lacks_is_refused() -> TestResult {
    let mut page: Page = serde_json::from_str(TEST_100)?;
    page.tracks.retain(|summary| summary.name != "Voix");
    let media = serde_json::from_str(TEST_MEDIA)?;
    let refused = Scene::assemble(vec![page], vec![media]);
    assert_eq!(
        refused,
        Err(SceneError::UnknownTrack(TrackId("5".to_owned())))
    );
    Ok(())
}

/// Les mutations qu'il tue : un clip placé par `end` plutôt que par sa
/// durée, qui ferait `[0, 3)` d'un clip sans durée ; une nature de piste
/// inconnue lue comme une autre (`#[serde(other)]`).
#[test]
fn a_page_with_an_element_out_of_time_does_not_decode() -> TestResult {
    let reply: Value = serde_json::from_str(TEST_100)?;
    let edits: [(&str, usize, &str, &str); 3] = [
        ("clips", 0, "duration", "0/1"),
        ("transitions", 0, "duration", "0/1"),
        ("tracks", 0, "kind", "wipe"),
    ];
    for (list, at, field, value) in edits {
        let mut broken = reply.clone();
        broken[list][at][field] = Value::from(value);
        let decoded = serde_json::from_value::<Page>(broken);
        assert!(
            decoded.is_err(),
            "{list}[{at}].{field} = {value} : {decoded:?}"
        );
    }
    serde_json::from_value::<Page>(reply)?;
    Ok(())
}
