//! Le titre de l'inspecteur reste entier (SV-500) : quelle que soit la
//! carte montrée — Réplique, Titre, Clip, Transition, ou rien de choisi —,
//! à la largeur minimale du panneau comme à sa largeur maximale, le mot
//! « Inspecteur » tient dans le panneau.
//!
//! Les projets sont ceux de `mouse.rs` (plan2 sur V1 en [120, 240) pixels,
//! une coupe en 3 s), de `titles.rs` (« Générique ») et de `subtitles.rs`
//! (« Bonjour. »). La police du poste est posée : sans elle, egui ne
//! mesure aucun glyphe, et rien ne passe la largeur du panneau.

use egui::panel::PanelState;
use egui::{Id, Rect, pos2};
use egui_kittest::kittest::Queryable;

use super::mouse::{accepts, on, press, release};
use super::subtitles::chosen;
use super::titles::{choose, titling};
use super::{Shown, TestResult};
use crate::SystemFont;
use crate::client::tests::captioning::subtitled;

/// La largeur de l'écran large du harnais, en points.
const SCREEN: f32 = 1_600.0;
/// La largeur d'un panneau de côté au moins, celle qu'egui lui donne.
pub(super) const NARROWEST: f32 = 96.0;
/// La largeur de l'inspecteur au plus, que le guide fixe (SV-492).
pub(super) const WIDEST: f32 = 400.0;

/// Le panneau de l'inspecteur posé à `width` points, puis les images où
/// il se dessine à cette largeur.
pub(super) fn resize(shown: &mut Shown, width: f32) {
    let outer_rect = Rect::from_min_max(pos2(SCREEN - width, 0.0), pos2(SCREEN, 900.0));
    let id = Id::new("inspecteur");
    shown
        .harness
        .ctx
        .data_mut(|data| data.insert_persisted(id, PanelState { outer_rect }));
    shown.harness.run_steps(8);
}

/// LE CRITÈRE, le panneau posé à chaque largeur : il reste dans la
/// fenêtre et sous sa largeur maximale, et le titre y tient entier.
fn title_fits(mut shown: Shown) -> TestResult {
    crate::apply(&shown.harness.ctx, SystemFont::detect()?);
    for width in [NARROWEST, WIDEST] {
        resize(&mut shown, width);
        let panel = PanelState::load(&shown.harness.ctx, Id::new("inspecteur"));
        let panel = panel.ok_or("pas de panneau de l'inspecteur")?.outer_rect;
        // Le panneau peut s'élargir à sa carte, jamais au-delà de sa
        // largeur maximale ni du bord de la fenêtre.
        assert!(panel.width() <= WIDEST + 0.5, "{width} : {panel:?}");
        assert!(panel.right() <= SCREEN + 0.5, "{width} : {panel:?}");
        let title = shown.harness.get_by_label("Inspecteur").rect();
        assert!(
            panel.contains_rect(title),
            "{width} : {title:?} hors de {panel:?}"
        );
    }
    Ok(())
}

/// La fenêtre large du projet de test, ses pistes montrées.
fn wide() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    Ok(shown)
}

/// Une réplique incrustée choisie, sa ligne « Hauteur » montrée.
pub(super) fn cue() -> Result<Shown, Box<dyn std::error::Error>> {
    chosen(subtitled)
}

/// Le titre « Générique » choisi, son style montré.
pub(super) fn title_layer() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Générique")?;
    shown.until_shown("Style du texte")?;
    Ok(shown)
}

/// plan2 choisi sur V1, ses cartes montrées.
pub(super) fn video_clip() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = wide()?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.until_shown("Vitesse")?;
    Ok(shown)
}

/// La coupe de V1 à 3 s choisie, sa transition montrée.
pub(super) fn transition() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = wide()?;
    shown
        .harness
        .get_by_label("Coupe de V1 à 00:00:03.000")
        .click();
    shown.until_shown("Retirer la transition")?;
    Ok(shown)
}

/// La mutation qu'elle tue, dans `window/panes.rs` : l'inspecteur qui
/// annonce au panneau la largeur de sa carte, et non celle reçue — la
/// ligne « Hauteur » d'une réplique passe la largeur maximale.
#[test]
fn the_title_fits_beside_a_cue() -> TestResult {
    title_fits(cue()?)
}

#[test]
fn the_title_fits_beside_a_title_layer() -> TestResult {
    title_fits(title_layer()?)
}

#[test]
fn the_title_fits_beside_a_clip() -> TestResult {
    title_fits(video_clip()?)
}

#[test]
fn the_title_fits_beside_a_transition() -> TestResult {
    title_fits(transition()?)
}

#[test]
fn the_title_fits_with_nothing_chosen() -> TestResult {
    title_fits(wide()?)
}
