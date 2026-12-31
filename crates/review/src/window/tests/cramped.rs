//! La fenêtre en 1280 × 720, un clip choisi (SV-492) : la petite fenêtre
//! du guide de design. L'inspecteur reste borné, et rien ne se pose sur
//! les contrôles du moniteur.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : plan2 sur V1,
//! sur [120, 240) pixels, sa carte Audio et sa ligne « Sonie cible ».

use egui::accesskit::Role;
use egui::panel::PanelState;
use egui::{Id, Rect, vec2};
use egui_kittest::kittest::Queryable;

use super::mouse::{accepts, on, press, release};
use super::{Shown, TestResult};
use crate::client::tests::bench::Bench;
use crate::client::tests::stub::{Answers, Mode};

/// La petite fenêtre du guide de design, en points.
const SMALL: [f32; 2] = [1_280.0, 720.0];
/// La largeur de l'inspecteur au plus, en points, que le guide fixe.
const INSPECTOR_MAX: f32 = 400.0;
/// La marge intérieure du panneau de côté.
const MARGIN: f32 = 12.0;

/// Les contrôles de la barre de transport, nommés.
const CONTROLS: [&str; 7] = [
    "Aller au début",
    "Image précédente",
    "Lire",
    "Image suivante",
    "Aller à la fin",
    "Boucle",
    "composé",
];

/// La petite fenêtre, plan2 choisi d'un clic, quelques images pour que
/// l'inspecteur prenne sa largeur.
fn chosen() -> Result<Shown, Box<dyn std::error::Error>> {
    let bench = Bench::serving(Mode::Serve, Answers::Each(accepts))?;
    let mut shown = Shown::framed(bench, vec2(SMALL[0], SMALL[1]));
    shown.until_shown("V1")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.harness.run_steps(8);
    shown.until_shown("Sonie cible")?;
    Ok(shown)
}

/// Les rectangles des contrôles du moniteur montrés, et ceux de l'instant
/// de la tête de lecture et de la durée.
fn controls(shown: &Shown) -> Vec<(String, Rect)> {
    let harness = &shown.harness;
    let named = CONTROLS.iter().filter_map(|label| {
        let node = harness.query_by_label(label)?;
        Some(((*label).to_owned(), node.rect()))
    });
    let times = ["Tête de lecture 00:", "/ 00:"].into_iter();
    let times = times.filter_map(|part| {
        let node = harness.query_by_label_contains(part)?;
        Some((part.to_owned(), node.rect()))
    });
    named.chain(times).collect()
}

/// LE CRITÈRE : avec plan2 choisi, aucun contrôle du moniteur n'en
/// recouvre un autre ; « composé » s'abrège ou se tait plutôt que de
/// passer sur « Aller à la fin ».
///
/// La mutation qu'elle tue, dans `window/monitor/aside.rs` : le texte
/// posé depuis le bord droit sans regarder où finit le dernier bouton.
#[test]
fn at_1280_with_a_clip_chosen_no_monitor_control_covers_another() -> TestResult {
    let shown = chosen()?;
    let shown_controls = controls(&shown);
    let end = shown
        .harness
        .get_by_role_and_label(Role::Button, "Aller à la fin");
    assert!(end.rect().width() > 0.0, "« Aller à la fin » absent");
    for (rank, (name, rect)) in shown_controls.iter().enumerate() {
        for (other, beside) in &shown_controls[rank + 1..] {
            let common = rect.intersect(*beside);
            let overlaps = common.width() > 0.5 && common.height() > 0.5;
            assert!(
                !overlaps,
                "« {name} » {rect:?} recouvre « {other} » {beside:?}"
            );
        }
    }
    Ok(())
}

/// LE CRITÈRE : avec plan2 choisi, sa ligne « Sonie cible » comprise,
/// l'inspecteur reste sous sa largeur maximale, et « Normaliser » tient
/// dans son panneau.
///
/// La mutation qu'elle tue, dans `window/panes.rs` et
/// `window/inspector/leveling.rs` : le panneau sans borne, ou la ligne
/// des cibles qui l'élargit au lieu de passer à la ligne.
#[test]
fn at_1280_with_a_clip_chosen_the_inspector_stays_under_its_maximum() -> TestResult {
    let shown = chosen()?;
    let panel = PanelState::load(&shown.harness.ctx, Id::new("inspecteur"));
    let panel = panel.ok_or("pas de panneau de l'inspecteur")?.outer_rect;
    assert!(
        panel.width() <= INSPECTOR_MAX + 0.5,
        "{} points",
        panel.width()
    );
    // Ni coupée ni posée sur le bord : la ligne est passée à la ligne.
    let normalize = shown
        .harness
        .get_by_role_and_label(Role::Button, "Normaliser");
    let inside = panel.shrink(MARGIN);
    assert!(
        inside.contains_rect(normalize.rect()),
        "{:?} hors de {inside:?}",
        normalize.rect()
    );
    Ok(())
}
