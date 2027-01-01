//! La scène dessinée dans un harnais `egui_kittest`, lue par son arbre
//! d'accessibilité : ce que chaque nœud nomme, et où il tombe.
//!
//! Chaque abscisse se lit depuis le repère `00:00:00.000` de la règle,
//! posé sur l'instant zéro d'une vue qui n'a pas défilé : l'épreuve ne lit
//! ni la largeur de la colonne des noms ni celle des marges. Les attendus
//! sont écrits à la main depuis les réponses du serveur recopiées
//! (`domain/scene/tests/*.json`), à 40 pixels par seconde : une seconde,
//! 40 pixels. Les abscisses attendues sont exactes, et l'égalité de
//! flottants est voulue : l'épreuve refuse le moindre écart.

#![expect(clippy::float_cmp, reason = "chaque abscisse attendue est exacte")]

use std::error::Error as StdError;

use egui::accesskit::Role;
use egui::{Rect, Shape, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use serde_json::{Value, json};

use super::{Sight, View, show};
use crate::album::Album;
use crate::client::tests::bench::{TEST_100, TEST_MEDIA};
use crate::domain::{Edit, Scene, Viewport};
use crate::window::captions::Captioner;
use crate::window::grip::Hand;
use crate::window::screen::Ask;

mod added;
mod empty;
mod lanes;
mod playhead;
mod ruler;
mod stacked;
mod wheel;

type TestResult = Result<(), Box<dyn StdError>>;

/// `timeline_inspect { limit: 100 }` sur `fixtures::with_text_layers()` et
/// un marqueur, dont le catalogue de médias est vide.
const RICHE_100: &str = include_str!("../../domain/scene/tests/riche-100.json");
const NO_MEDIA: &str = r#"{"media": [], "next_cursor": null}"#;

/// Le repère de la règle posé sur l'instant zéro.
const ZERO: &str = "00:00:00.000";

/// La scène et ce que la vue en montre, que l'épreuve change entre deux
/// images ; la main, et chaque opération qu'elle a rendue. Aucun
/// sous-titre n'y est lu.
struct Drawn {
    scene: Scene,
    sight: Sight,
    hand: Hand,
    captioner: Captioner,
    edits: Vec<Edit>,
    album: Album,
}

/// La scène dessinée sur 1 000 pixels de large.
fn drawn(scene: Scene, sight: Sight) -> Harness<'static, Drawn> {
    let drawn = Drawn {
        scene,
        sight,
        hand: Hand::default(),
        captioner: Captioner::default(),
        edits: Vec::new(),
        album: Album::new(None),
    };
    Harness::builder()
        .with_size(vec2(1_000.0, 400.0))
        .build_ui_state(
            |ui, drawn: &mut Drawn| {
                let view = View {
                    scene: &drawn.scene,
                    subtitles: None,
                    hushed: None,
                    free: true,
                    sight: &mut drawn.sight,
                    hand: &mut drawn.hand,
                    captioner: &mut drawn.captioner,
                    album: &drawn.album,
                    listening: None,
                    fill: false,
                    curves: &[],
                    inside: &crate::window::inside::Inside::default(),
                };
                if let Some(Ask::Write(edit)) = show(ui, view) {
                    drawn.edits.push(edit);
                }
            },
            drawn,
        )
}

fn scene(page: &str, media: &str) -> Result<Scene, Box<dyn StdError>> {
    let page = serde_json::from_str(page)?;
    let media = serde_json::from_str(media)?;
    Ok(Scene::assemble(vec![page], vec![media])?)
}

fn node<'t>(harness: &'t Harness<'_, Drawn>, label: &'t str) -> Result<Node<'t>, String> {
    harness
        .query_by_label(label)
        .ok_or_else(|| format!("« {label} » absent : {:?}", harness.root()))
}

/// Le bord gauche du temps : l'abscisse du repère de l'instant zéro.
fn origin(harness: &Harness<'_, Drawn>) -> Result<f32, String> {
    Ok(node(harness, ZERO)?.rect().left())
}

/// L'étendue horizontale de `rect`, depuis `origin`.
fn from(origin: f32, rect: Rect) -> (f32, f32) {
    (rect.left() - origin, rect.right() - origin)
}

/// L'identifiant, écrit, du nœud de la piste qui porte le nœud `label`.
fn lane_of(harness: &Harness<'_, Drawn>, label: &str) -> Result<String, String> {
    let parent = node(harness, label)?.parent().ok_or("sans parent")?;
    Ok(format!("{:?}", parent.accesskit_node().id()))
}

/// Les mutations qu'il tue, dans `window/timeline.rs` : un clip libellé de
/// son identifiant au lieu du nom de son média ; un pavé décalé de sa
/// durée ; la vue posée sans le bord gauche du temps, sur la colonne des
/// noms ; les pistes empilées à l'envers ; une piste nommée par son
/// identifiant ; un pavé posé sur le `Ui` de la vue, hors du nœud de sa
/// piste.
#[test]
fn the_test_project_draws_three_shots_on_v1_and_the_voice_below() -> TestResult {
    let harness = drawn(scene(TEST_100, TEST_MEDIA)?, Sight::default());
    let origin = origin(&harness)?;
    let spans = [
        ("plan1.mp4", (0.0, 120.0)),
        ("plan2.mp4", (120.0, 240.0)),
        ("plan3.mp4", (240.0, 360.0)),
        ("voix.wav", (40.0, 440.0)),
    ];
    for (label, span) in spans {
        assert_eq!(from(origin, node(&harness, label)?.rect()), span, "{label}");
    }
    for shot in ["plan1.mp4", "plan2.mp4", "plan3.mp4"] {
        assert_eq!(lane_of(&harness, shot)?, lane_of(&harness, "V1")?, "{shot}");
    }
    assert_eq!(lane_of(&harness, "voix.wav")?, lane_of(&harness, "Voix")?);
    let (video, voice) = (node(&harness, "V1")?.rect(), node(&harness, "Voix")?.rect());
    assert!(video.bottom() <= voice.top(), "{video:?} {voice:?}");
    assert!(video.right() <= origin, "{video:?} passe le bord du temps");
    Ok(())
}

/// Les rectangles que la dernière image a peints.
fn painted(harness: &Harness<'_, Drawn>) -> Vec<Rect> {
    let shapes = &harness.output().shapes;
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Rect(shape) => Some(shape.rect),
            _ => None,
        })
        .collect()
}

/// Chaque pavé est peint là où l'arbre le place : l'arbre seul ne voit pas
/// un pavé que l'écran montre ailleurs.
///
/// La mutation qu'il tue, dans `window/timeline.rs` : les bornes d'un pavé
/// inversées, que l'arbre remet dans l'ordre — accesskit en rend la boîte
/// englobante — et qui passent l'épreuve d'avant.
#[test]
fn each_clip_is_painted_where_the_tree_places_it() -> TestResult {
    let harness = drawn(scene(TEST_100, TEST_MEDIA)?, Sight::default());
    let painted = painted(&harness);
    for label in ["plan1.mp4", "plan2.mp4", "plan3.mp4", "voix.wav"] {
        let rect = node(&harness, label)?.rect();
        assert!(painted.contains(&rect), "{label} {rect:?} : {painted:?}");
    }
    Ok(())
}

/// Les mutations qu'il tue, dans `window/timeline.rs` : un fondu posé
/// après sa coupe au lieu d'être centré sur elle, un fondu jamais dessiné,
/// un fondu libellé.
#[test]
fn each_fade_is_drawn_across_its_cut_without_a_label() -> TestResult {
    let harness = drawn(scene(TEST_100, TEST_MEDIA)?, Sight::default());
    let origin = origin(&harness)?;
    let video = node(&harness, "V1")?.parent().ok_or("V1 sans piste")?;
    let fades: Vec<Node<'_>> = video.query_all_by_role(Role::Unknown).collect();
    let spans: Vec<(f32, f32)> = fades.iter().map(|fade| from(origin, fade.rect())).collect();
    assert_eq!(spans, [(110.0, 130.0), (230.0, 250.0)]);
    for fade in fades {
        let said = (fade.accesskit_node().label(), fade.value());
        assert_eq!(said, (None, None), "{fade:?}");
    }
    Ok(())
}

/// Les mutations qu'il tue : un calque libellé de son identifiant, un
/// calque jamais dessiné (`window/timeline.rs`) ; un marqueur posé au bord
/// gauche de la vue au lieu de son instant, un marqueur jamais dessiné
/// (`window/marks.rs`).
#[test]
fn a_layer_shows_its_text_and_a_marker_its_label_at_its_instant() -> TestResult {
    let harness = drawn(scene(RICHE_100, NO_MEDIA)?, Sight::default());
    let origin = origin(&harness)?;
    assert_eq!(from(origin, node(&harness, "Titre")?.rect()), (0.0, 80.0));
    let lower = node(&harness, "Tiers inférieur")?.rect();
    assert_eq!(from(origin, lower), (80.0, 200.0));
    assert_eq!(lane_of(&harness, "Titre")?, lane_of(&harness, "Titres")?);
    assert_eq!(node(&harness, "revue")?.rect().left() - origin, 60.0);
    Ok(())
}

/// Une timeline de `fixtures::large(1_000)`, dans la forme du fil : une
/// piste V1, mille clips d'une seconde bout à bout, chacun libellé de son
/// média faute de catalogue.
fn large() -> Result<Scene, Box<dyn StdError>> {
    let clips: Vec<Value> = (0..1_000)
        .map(|n| {
            json!({ "id": (n + 1).to_string(), "track_id": "0", "media_id": n.to_string(),
                    "position": format!("{n}/1"), "duration": "1/1",
                    "source": { "start": "0/1", "duration": "1/1" }, "speed": "1/1" })
        })
        .collect();
    let page = json!({
        "duration": "1000/1", "frame_rate": "25/1", "resolution": { "width": 1920, "height": 1080 },
        "tracks": [{ "track_id": "0", "kind": "video", "name": "V1", "muted": false, "locked": false }],
        "clips": clips, "layers": [], "transitions": [], "markers": [], "next_cursor": null,
    });
    scene(&page.to_string(), NO_MEDIA)
}

/// La borne : 1 000 pixels de large montrent au plus 25 s à 40 pixels par
/// seconde, donc 26 clips d'une seconde au plus.
///
/// Les mutations qu'elle tue, dans `window/timeline.rs` : la rangée
/// entière dessinée au lieu de sa fenêtre, qui en montre mille ; la
/// fenêtre prise à l'instant zéro au lieu du bord gauche de la vue, qui
/// montre les clips 0 et suivants.
#[test]
fn only_the_clips_the_view_shows_are_drawn() -> TestResult {
    let scene = large()?;
    let view = Viewport::default().scrolled(20_000, scene.extent());
    let sight = Sight {
        view,
        ..Sight::default()
    };
    let harness = drawn(scene, sight);
    let lane = node(&harness, "V1")?.parent().ok_or("V1 sans piste")?;
    let shown: Vec<String> = lane
        .query_all_by_role(Role::Label)
        .filter_map(|clip| clip.value())
        .filter(|label| label != "V1")
        .collect();
    assert!(shown.len() <= 26, "{} clips dessinés", shown.len());
    assert_eq!(shown.first().map(String::as_str), Some("500"));
    let expected: Vec<String> = (500..500 + shown.len()).map(|n| n.to_string()).collect();
    assert_eq!(shown, expected);
    Ok(())
}
