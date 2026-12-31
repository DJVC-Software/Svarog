//! La rétention au-dessus des pistes (SV-464) : les décrochages se
//! nomment à leur instant, un clic y pose la tête de lecture, et la
//! fenêtre ne garde que les courbes de son projet.

use std::path::PathBuf;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_timeline::{MomentKind, Timecode};

use super::band;
use crate::client::tests::bench::{TEST_100, TEST_MEDIA};
use crate::domain::Scene;
use crate::insight::Curves;
use crate::insight::curves::Overlay;
use crate::insight::engine::drops::hazard::Spike;
use crate::window::timeline::Sight;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Ce que l'épreuve dessine.
struct Drawn {
    scene: Scene,
    sight: Sight,
    overlays: Vec<Overlay>,
}

/// La courbe d'un post du projet `project`, un décrochage à 7 s après une
/// coupe.
fn overlay(project: &str) -> Overlay {
    Overlay {
        project: PathBuf::from(project),
        network: "TikTok".to_owned(),
        at: 0,
        curve: (0..=10)
            .map(|second| 1.0 - 0.05 * f64::from(second))
            .collect(),
        spikes: vec![Spike {
            at: 7.0,
            lost: 0.06,
            excess: 2.6,
            after: vec![MomentKind::Cut],
        }],
    }
}

fn drawn() -> Result<Harness<'static, Drawn>, Box<dyn std::error::Error>> {
    let pages = vec![serde_json::from_str(TEST_100)?];
    let media = vec![serde_json::from_str(TEST_MEDIA)?];
    let state = Drawn {
        scene: Scene::assemble(pages, media)?,
        sight: Sight::default(),
        overlays: vec![overlay("/projets/test.svarog")],
    };
    Ok(Harness::builder()
        .with_size(vec2(1_000.0, 200.0))
        .build_ui_state(
            |ui, drawn: &mut Drawn| {
                band(ui, &drawn.overlays, (&drawn.scene, true), &mut drawn.sight);
            },
            state,
        ))
}

#[test]
fn a_click_on_a_drop_puts_the_playhead_on_its_instant() -> TestResult {
    let mut harness = drawn()?;
    harness.run();
    harness.get_by_label("Décrochage à 0:07").click();
    harness.run();
    assert_eq!(harness.state().sight.playhead, Timecode::new(7, 1)?);
    Ok(())
}

#[test]
fn the_window_keeps_only_the_curves_of_its_project() {
    let curves = Curves(vec![
        overlay("/projets/test.svarog"),
        overlay("/ailleurs/autre.svarog"),
    ]);
    let kept = curves.of(std::path::Path::new("/projets/test.svarog"));
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].project, PathBuf::from("/projets/test.svarog"));
}
