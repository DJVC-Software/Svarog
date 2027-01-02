//! L'image du paquet Suivi de mouvement (SV-545) : la mire qui traverse
//! l'image, générée par `ffmpeg -f lavfi`, posée dans un projet 9:16 ;
//! dans l'onglet Extensions, « Détecter et suivre le sujet » réglé sur un objet, son
//! cadre de départ tapé, lancé pour de bon ; sa réponse sous la carte, et
//! dans l'inspecteur la carte Transformation du clip qui en a reçu les
//! images clés, le moniteur à 2 s sur la mire recadrée. En grande
//! fenêtre, puis en 1280 × 720. Ce que `just capture` écrit dans
//! `target/captures/`.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use egui::accesskit::Role;
use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{Bench, SystemFont};

use super::example::{Asleep, example, only};
use super::paint::Painter;
use super::shown::Shown;
use super::subjects::{START, filmed, laid, opencv};
use super::{Bounded, Site};

const LARGE: &str = "../../target/captures/paquet-suivi.png";
const SMALL: &str = "../../target/captures/paquet-suivi-1280.png";

/// L'étiquette du champ du cadre de départ, telle que le paquet la donne.
const BOX: &str = "Cadre de départ (x, y, l, h en %)";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_subject_package_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let test = "the_subject_package";
    let Some(examples) = example(test) else {
        return Ok(());
    };
    if !opencv(test)? {
        return Ok(());
    }
    let site = Site::new("capture-suivi")?;
    filmed(&site)?;
    laid(&site)?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let (mut shown, session) = Shown::served(&site, &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    let bench = launched(&runtime, &examples, &site, session)?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.extend(bench);
    shown.harness.run_steps(32);
    tracked(&mut shown)?;
    for _ in 0..2 {
        shown
            .harness
            .key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
        shown.harness.step();
    }
    shown.harness.run_steps(64);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}

/// Le paquet lancé pour de bon, montant par `session`.
fn launched(
    runtime: &Bounded,
    examples: &Path,
    site: &Site,
    session: svarog_review::Session,
) -> Result<Bench, Box<dyn StdError>> {
    let wake: Arc<dyn svarog_review::Wake> = Arc::new(Asleep);
    let journals = site.dir.join("journaux");
    Ok(Bench::start(
        runtime.runtime()?.handle(),
        only(examples, "suivi"),
        &journals,
        (session, wake),
    ))
}

/// Le clip de la mire choisi, l'outil réglé sur un objet, son cadre tapé,
/// puis Lancer, jusqu'à la réponse.
fn tracked(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    chosen(shown, "carre.mp4")?;
    shown.harness.get_by_label("Extensions").scroll_to_me();
    shown.harness.run_steps(32);
    shown.harness.get_by_label("Extensions").click();
    shown.until(|shown| shown.shows("Détecter et suivre le sujet"))?;
    under(shown, "Sujet", Role::ComboBox)?;
    shown.harness.get_by_label("objet").click();
    shown.harness.run_steps(4);
    under(shown, BOX, Role::TextInput)?;
    let focused = shown.harness.query_all_by_role(Role::TextInput);
    let focused = focused.into_iter().find(egui_kittest::Node::is_focused);
    focused.ok_or("champ du cadre sans focus")?.type_text(START);
    shown.harness.run_steps(4);
    shown.harness.get_by_label("Lancer").click();
    let minute = Duration::from_secs(60);
    shown.until_within(minute, |shown| {
        shown
            .harness
            .query_all_by_label_contains("recadrage posé")
            .next()
            .is_some()
    })?;
    Ok(())
}

/// Clic sur le clip `label` de la timeline : le plus à droite des nœuds
/// qui le nomment, le panneau Médias le nommant aussi.
fn chosen(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let nodes = shown.harness.query_all_by_label(label);
    let node = nodes.max_by(|a, b| left(a).total_cmp(&left(b)));
    node.ok_or_else(|| format!("« {label} » absent"))?.click();
    shown.harness.step();
    Ok(())
}

/// Clic sur le premier réglage de rôle `role` sous l'étiquette `label`
/// du formulaire.
fn under(shown: &mut Shown, label: &str, role: Role) -> Result<(), Box<dyn StdError>> {
    let below = shown.harness.get_by_label(label).rect().bottom();
    let nodes = shown.harness.query_all_by_role(role);
    let node = nodes
        .filter(|node| node.rect().top() >= below)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .ok_or_else(|| format!("rien sous « {label} »"))?;
    node.click();
    shown.harness.run_steps(4);
    Ok(())
}
