//! La bande des pistes : elle ne déborde pas de la vue, défile sous la
//! molette tournée sur les noms, et une barre le dit ; un nom plus large que
//! sa colonne finit par « … » et se lit entier au survol ; un bord de clip
//! montre le curseur de redimensionnement, sauf sur une piste verrouillée,
//! qui le dit sous son nom.

#![expect(clippy::float_cmp, reason = "l'abscisse attendue est exacte")]

use egui::accesskit::{Role, Toggled};
use egui::{CursorIcon, Event, Modifiers, MouseWheelUnit, Shape, TouchPhase, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::{Drawn, NO_MEDIA, Sight, TEST_100, TEST_MEDIA, TestResult, drawn, node, origin, scene};
use crate::domain::{Viewport, ZoomStep};
use crate::font::SystemFont;

/// Une page où chaque nom de `names` est une piste vidéo, qui porte un clip
/// d'une seconde à l'instant zéro.
pub(super) fn tracks(names: &[&str]) -> String {
    let tracks: Vec<Value> = (0..names.len())
        .zip(names)
        .map(|(n, name)| {
            json!({ "track_id": n.to_string(), "kind": "video", "name": name, "muted": false, "locked": false })
        })
        .collect();
    let clips: Vec<Value> = (0..names.len())
        .map(|n| {
            json!({ "id": (100 + n).to_string(), "track_id": n.to_string(), "media_id": "m",
                    "position": "0/1", "duration": "1/1",
                    "source": { "start": "0/1", "duration": "1/1" }, "speed": "1/1" })
        })
        .collect();
    let page = json!({
        "duration": "1/1", "frame_rate": "25/1", "resolution": { "width": 1920, "height": 1080 },
        "tracks": tracks, "clips": clips,
        "layers": [], "transitions": [], "markers": [], "next_cursor": null,
    });
    page.to_string()
}

/// Une image de molette sans Ctrl, qui déplace le contenu de `points` vers
/// le bas : négatifs, ils font descendre la vue.
fn roll(points: f32) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, points),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    }
}

/// Vingt pistes vidéo, 720 points, dans une vue de 400, la plus haute en
/// haut (SV-442) : la plus basse, P01, n'est pas montrée, et une barre dit qu'il en reste ; la molette tournée sur les
/// noms la fait monter jusqu'au bas de la vue, sans toucher au temps. Les
/// deux pistes du projet de test tiennent, et n'ont pas de barre.
///
/// Les mutations qu'il tue, dans `window/timeline.rs` et `window/lanes.rs` :
/// la vue allouée à la hauteur de toutes ses pistes, qui pose la dernière à
/// 772 points ; la molette sur les noms jamais lue, ou lue comme sur le
/// temps, qui déplace le repère de l'instant zéro ; la barre jamais
/// dessinée, ou dessinée quand tout tient.
#[test]
fn twenty_lanes_scroll_under_their_names_and_a_bar_says_so() -> TestResult {
    let fitting = drawn(scene(TEST_100, TEST_MEDIA)?, Sight::default());
    assert!(
        fitting.query_by_role(Role::ScrollBar).is_none(),
        "barre sur deux pistes"
    );
    let names: Vec<String> = (1..=20).map(|n| format!("P{n:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut harness = drawn(scene(&tracks(&names), NO_MEDIA)?, Sight::default());
    assert!(
        harness.query_by_role(Role::ScrollBar).is_some(),
        "aucune barre"
    );
    assert!(harness.query_by_label("P01").is_none(), "P01 montrée");
    let origin_before = origin(&harness)?;
    let first = node(&harness, "P20")?.rect();
    harness.hover_at(first.center());
    harness.step();
    for _ in 0..10 {
        harness.event(roll(-100.0));
        harness.step();
    }
    harness.run_steps(8);
    let last = node(&harness, "P01")?.rect();
    assert!(last.bottom() <= 400.0, "P01 en {last:?}");
    assert!(
        harness.query_by_label("P20").is_none(),
        "P20 encore montrée"
    );
    assert_eq!(origin(&harness)?, origin_before);
    Ok(())
}

/// Le texte que la dernière image a peint pour `name`.
fn painted(harness: &Harness<'_, Drawn>, name: &str) -> Option<(f32, bool)> {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.text() == name => {
                Some((text.pos.x + text.galley.size().x, text.galley.elided))
            }
            _ => None,
        })
}

/// Deux pistes dont les noms ne diffèrent qu'au-delà de leur colonne, à la
/// police du poste : chacun finit par « … » avant le bord du temps, et le
/// survol du premier le montre entier, une seconde fois dans l'arbre.
///
/// Sans police, egui ne mesure aucun glyphe et ne coupe rien : l'épreuve
/// prend celle que la fenêtre prendrait, et tombe sur un poste qui n'en a
/// aucune, au lieu de passer à vide.
///
/// Les mutations qu'il tue, dans `window/lanes.rs` : le nom posé sans
/// largeur, qui dépasse sur le temps et que la colonne coupe net ; le nom
/// entier jamais montré au survol.
#[test]
fn a_name_wider_than_its_column_ends_in_an_ellipsis_and_shows_whole_on_hover() -> TestResult {
    let font = SystemFont::detect()?;
    let names = [
        "Voix off, première prise du matin",
        "Voix off, seconde prise du matin",
    ];
    let mut harness = drawn(scene(&tracks(&names), NO_MEDIA)?, Sight::default());
    crate::apply(&harness.ctx, font);
    harness.run();
    let origin = origin(&harness)?;
    for name in names {
        let (right, elided) = painted(&harness, name).ok_or(format!("{name} non peint"))?;
        assert!(elided, "{name} entier");
        assert!(
            right <= origin,
            "{name} jusqu'à {right}, le temps à {origin}"
        );
    }
    let first = node(&harness, names[0])?.rect();
    harness.hover_at(first.center());
    harness.run_steps(64);
    assert_eq!(harness.query_all_by_label(names[0]).count(), 2);
    assert_eq!(harness.query_all_by_label(names[1]).count(), 1);
    Ok(())
}

/// Le curseur que la dernière image demande, le pointeur `x` pixels après
/// `origin` à la hauteur `y`.
fn cursor_at(harness: &mut Harness<'_, Drawn>, origin: f32, (x, y): (f32, f32)) -> CursorIcon {
    harness.hover_at(pos2(origin + x, y));
    harness.step();
    harness.output().platform_output.cursor_icon
}

/// Plan3 sur [240, 360) pixels : à un pixel de sa fin, bord libre, le
/// curseur de redimensionnement ; à moins de trois pixels de la coupe
/// avec plan2, d'un côté ou de l'autre, la colonne du roll (SV-482) ; à
/// cinq, dans plan3 ou dans plan2, le redimensionnement du rognage ; à
/// dix, et au milieu, aucun. À 5 pixels par seconde, plan3 sur [30, 45)
/// n'a que 15 pixels, et ses bords le tiers, 5 : à un pixel de son début,
/// le roll, à quatre le rognage, à cinq c'est le corps.
///
/// Les mutations qu'il tue, dans `window/grip/hold.rs` : le curseur jamais
/// demandé ; un bord de six pixels quelle que soit la largeur du clip,
/// qui ne lui laisserait que trois pixels de corps ; le bord commun pris
/// pour un bord libre.
#[test]
fn an_edge_of_a_clip_shows_the_resize_cursor() -> TestResult {
    let mut harness = drawn(scene(TEST_100, TEST_MEDIA)?, Sight::default());
    let origin = origin(&harness)?;
    let y = node(&harness, "plan3.mp4")?.rect().center().y;
    let (resize, roll) = (CursorIcon::ResizeHorizontal, CursorIcon::ResizeColumn);
    assert_eq!(cursor_at(&mut harness, origin, (241.0, y)), roll);
    assert_eq!(cursor_at(&mut harness, origin, (238.0, y)), roll);
    assert_eq!(cursor_at(&mut harness, origin, (245.0, y)), resize);
    assert_eq!(cursor_at(&mut harness, origin, (235.0, y)), resize);
    assert_eq!(
        cursor_at(&mut harness, origin, (250.0, y)),
        CursorIcon::Default
    );
    assert_eq!(
        cursor_at(&mut harness, origin, (300.0, y)),
        CursorIcon::Default
    );
    assert_eq!(cursor_at(&mut harness, origin, (359.0, y)), resize);
    let far = [ZoomStep::Out; 3]
        .into_iter()
        .fold(Viewport::default(), |view, step| {
            view.zoomed(step, 0, harness.state().scene.extent())
        });
    harness.state_mut().sight.view = far;
    assert_eq!(cursor_at(&mut harness, origin, (31.0, y)), roll);
    assert_eq!(cursor_at(&mut harness, origin, (34.0, y)), resize);
    assert_eq!(cursor_at(&mut harness, origin, (44.0, y)), resize);
    assert_eq!(
        cursor_at(&mut harness, origin, (35.0, y)),
        CursorIcon::Default
    );
    Ok(())
}

/// La page du projet de test retouchée par `edit`.
fn test_page(edit: impl FnOnce(&mut Value)) -> Result<String, Box<dyn std::error::Error>> {
    let mut page: Value = serde_json::from_str(TEST_100)?;
    edit(&mut page);
    Ok(page.to_string())
}

/// V1 verrouillée : à un pixel du bord d'entrée de plan3, aucun curseur
/// de redimensionnement, un appui n'y prenant rien ; la voix, sur Voix
/// ouverte, garde le sien. Sous le nom de V1, le cadenas est allumé ; sous
/// celui de Voix, éteint. Plan3 lié à la voix et Voix verrouillée : le bord de plan3 n'a
/// plus de curseur non plus, un rognage de plan3 rognant la voix.
///
/// Les mutations qu'il tue, dans `window/grip.rs` et `window/lanes.rs` : le
/// curseur demandé sans demander si l'appui prendrait, qui promet un
/// rognage qui ne part pas ; le verrou jamais dit.
#[test]
fn an_edge_on_a_locked_track_shows_no_resize_cursor_and_the_track_says_so() -> TestResult {
    let locked = test_page(|page| page["tracks"][0]["locked"] = json!(true))?;
    let mut harness = drawn(scene(&locked, TEST_MEDIA)?, Sight::default());
    let left = origin(&harness)?;
    let plan3 = node(&harness, "plan3.mp4")?.rect().center().y;
    let voice = node(&harness, "voix.wav")?.rect().center().y;
    let resize = CursorIcon::ResizeHorizontal;
    assert_eq!(
        cursor_at(&mut harness, left, (241.0, plan3)),
        CursorIcon::Default
    );
    assert_eq!(cursor_at(&mut harness, left, (41.0, voice)), resize);
    let lane = |node: &egui_kittest::Node<'_>| Some(node.parent()?.accesskit_node().id());
    let lock = |name: &str| {
        let row = lane(&harness.query_by_label(name)?);
        let mut locks = harness.query_all_by_label("Verrouillée");
        let lock = locks.find(|lock| lane(lock) == row)?;
        lock.accesskit_node().toggled()
    };
    assert_eq!(lock("V1"), Some(Toggled::True));
    assert_eq!(lock("Voix"), Some(Toggled::False));
    let member = test_page(|page| {
        page["tracks"][1]["locked"] = json!(true);
        page["clips"][2]["link_group_id"] = json!("17");
        page["clips"][3]["link_group_id"] = json!("17");
    })?;
    let mut linked = drawn(scene(&member, TEST_MEDIA)?, Sight::default());
    let left = origin(&linked)?;
    let plan3 = node(&linked, "plan3.mp4")?.rect().center().y;
    assert_eq!(
        cursor_at(&mut linked, left, (241.0, plan3)),
        CursorIcon::Default
    );
    Ok(())
}
