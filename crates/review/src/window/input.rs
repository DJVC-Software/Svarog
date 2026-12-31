//! La molette sur la vue (SV-242) : elle fait défiler la timeline, et,
//! sous Ctrl ou d'un pincement, zoome autour du pointeur. Sur les noms des
//! pistes, son sens vertical fait défiler les pistes (`lanes.rs`).
//!
//! **Le clavier zoome aussi** (SV-398) : + et -, autour de la tête de
//! lecture, comme dans Premiere ou Resolve. Le menu Affichage (SV-418)
//! passe par le même cran, et y ajoute « Ajuster la timeline » : toute la
//! timeline dans la largeur de la vue, au plus grand cran où elle tient.
//!
//! **Aucun appel au serveur.** La scène est lue entière, une fois, à
//! l'attache (`client/read.rs`) : la plage connue est la timeline entière,
//! et défiler ou zoomer ne change que la `Viewport`. Aucune lecture ne part
//! pendant le geste ni après : relue à chaque geste, la vue ferait demain,
//! sur le serveur que la fenêtre partagera avec l'agent (SV-275), une
//! charge sur ses appels.
//!
//! **Le pixel entier se décide ici.** egui rend la molette en points
//! fractionnaires, un cran lissé sur plusieurs images ; la vue ne se décale
//! que de pixels entiers, pour que son bord gauche reste sur sa grille
//! (`domain/view.rs`). La fraction se garde d'une image à l'autre :
//! arrondie à chaque image, elle se perdrait, et 2,5 points par image
//! avanceraient de 3, ou de 2.
//!
//! **Un cran de molette, un cran de zoom.** egui rend la molette sous Ctrl
//! et le pincement en facteur d'échelle par image, et lisse lui aussi le
//! cran de molette sur plusieurs images. Le logarithme de ces facteurs
//! s'accumule, et se rend en crans de zoom arrondis au plus proche, un cran
//! de zoom par cran de molette. Compter un cran par image où le facteur
//! bouge en ferait plusieurs d'un seul cran de molette ; attendre le cran
//! entier en perdrait, la somme des facteurs lissés pouvant tomber un rien
//! sous lui.

#[cfg(test)]
mod tests;

use egui::{Key, Modifiers, Rect, Ui};

use super::timeline::{Sight, whole_pixels};
use crate::domain::{Extent, Viewport, ZoomStep};

/// Ce que le menu Affichage demande à la vue, appliqué à l'image où la
/// timeline connaît sa largeur ; d'ici là, la mémoire d'egui le garde,
/// comme l'aide garde son ouverture (`help.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Framing {
    /// Un cran, comme + ou -.
    Zoom(ZoomStep),
    /// Toute la timeline dans la vue.
    Fit,
}

/// Les crans de zoom que la vue a au plus : la recherche du cadrage s'y
/// arrête quoi qu'il arrive.
const NOTCHES: usize = 64;

/// Ce que la molette a laissé en deçà d'un pixel et d'un cran de zoom,
/// d'une image à l'autre.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Wheel {
    /// Les points de défilement pas encore rendus en pixels.
    points: f32,
    /// Le logarithme de l'échelle pas encore rendu en crans.
    zoom: f32,
}

impl Wheel {
    /// Les pixels entiers qu'atteignent `points` ajoutés au reste de la
    /// molette ; la fraction reste pour l'image suivante.
    ///
    /// Des points qui ne sont pas un nombre fini ne décalent rien et ne
    /// touchent pas au reste : gardés, ils l'empoisonneraient pour toutes
    /// les images suivantes.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "une valeur entière ; le cast sature au-delà d'un i32"
    )]
    fn pixels(&mut self, points: f32) -> i32 {
        let total = self.points + points;
        if !total.is_finite() {
            return 0;
        }
        let whole = total.trunc();
        self.points = total - whole;
        whole as i32
    }

    /// Les crans de zoom qu'atteint le facteur `factor` ajouté au reste de
    /// la molette, `notch` étant le logarithme d'un cran de molette sous
    /// Ctrl : positif pour zoomer, négatif pour dézoomer.
    ///
    /// Un facteur nul, celui d'un pincement dont les doigts se rejoignent,
    /// ne zoome pas et ne touche pas au reste : son logarithme infini
    /// l'empoisonnerait.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "une valeur entière et finie ; le cast sature au-delà d'un i32"
    )]
    fn steps(&mut self, factor: f32, notch: f32) -> i32 {
        let total = self.zoom + factor.ln();
        let steps = (total / notch).round();
        if !steps.is_finite() {
            return 0;
        }
        self.zoom = total - steps * notch;
        steps as i32
    }
}

/// Décale puis zoome la vue de `sight` selon ce que la molette a donné
/// pendant cette image, `area` étant la part où le temps se dessine et
/// `extent` ce que la scène porte.
pub(super) fn steer(ui: &Ui, sight: &mut Sight, area: Rect, extent: Extent) {
    let (scroll, factor, pointer) = ui.input(|input| {
        let pointer = input.pointer.hover_pos();
        (input.smooth_scroll_delta, input.zoom_delta(), pointer)
    });
    // Le logarithme de ce qu'egui fait d'un cran de molette sous Ctrl :
    // `exp(scroll_zoom_speed × line_scroll_speed)`.
    let notch = ui.ctx().options(|options| {
        let input = &options.input_options;
        input.scroll_zoom_speed * input.line_scroll_speed
    });
    // egui donne le sens où va le contenu : quand il part vers la gauche,
    // ou vers le haut sous une molette verticale, la vue avance vers la fin
    // de la timeline, ou vers les dernières pistes sur leurs noms.
    let on_names = pointer.is_some_and(|pos| pos.x < area.left());
    let along = if on_names {
        sight.top -= finite(scroll.y);
        scroll.x
    } else {
        scroll.x + scroll.y
    };
    let pixels = sight.wheel.pixels(-along);
    let mut view = sight.view.scrolled(pixels, extent);
    let steps = sight.wheel.steps(factor, notch);
    let step = if steps < 0 {
        ZoomStep::Out
    } else {
        ZoomStep::In
    };
    let at = pointer.map_or(0, |pos| whole_pixels((pos.x - area.left()).round()));
    for _ in 0..steps.unsigned_abs() {
        view = view.zoomed(step, at, extent);
    }
    sight.view = view;
}

/// Les touches + (ou =, la même sans Maj sur un clavier QWERTY) et - : un
/// cran de zoom autour de la tête de lecture de `sight`, ou du bord de la vue
/// le plus proche si elle est hors de `area` (SV-398). Rien sous un champ
/// de texte, où ces touches s'écrivent ; Ctrl+= et Ctrl+- restent à
/// eframe, qui y règle l'échelle de toute la fenêtre.
pub(super) fn zoom_keys(ui: &Ui, sight: &mut Sight, area: Rect, extent: Extent) {
    let typing = ui.ctx().text_edit_focused();
    let keyed = ui.ctx().input_mut(|input| {
        let mut pressed = |key| !typing && input.consume_key(Modifiers::NONE, key);
        if pressed(Key::Plus) || pressed(Key::Equals) {
            Some(ZoomStep::In)
        } else {
            pressed(Key::Minus).then_some(ZoomStep::Out)
        }
    });
    let asked = ui.ctx().data_mut(|data| {
        let asked = data.get_temp(framing_id());
        data.remove::<Framing>(framing_id());
        asked
    });
    let step = match keyed.map(Framing::Zoom).or(asked) {
        Some(Framing::Zoom(step)) => step,
        Some(Framing::Fit) => {
            sight.view = fitted(sight.view, whole_pixels(area.width()), extent);
            return;
        }
        None => return,
    };
    let at = sight.view.x_of(sight.playhead).clamp(0.0, area.width());
    sight.view = sight.view.zoomed(step, whole_pixels(at), extent);
}

/// Demande `framing` à la prochaine image de la timeline.
pub(super) fn frame(ctx: &egui::Context, framing: Framing) {
    ctx.data_mut(|data| data.insert_temp(framing_id(), framing));
}

/// L'identifiant sous lequel la mémoire d'egui garde le cadrage demandé.
fn framing_id() -> egui::Id {
    egui::Id::new("cadrage demandé")
}

/// `view` au plus grand cran où toute la timeline de `extent` tient dans
/// `width` pixels, son début au bord gauche.
fn fitted(view: Viewport, width: u32, extent: Extent) -> Viewport {
    let mut view = view.scrolled(i32::MIN, extent);
    for _ in 0..NOTCHES {
        let closer = view.zoomed(ZoomStep::In, 0, extent);
        if closer == view {
            break;
        }
        view = closer;
    }
    let covers = |view: &Viewport| {
        view.visible(width)
            .is_some_and(|shown| shown.end() >= extent.end)
    };
    for _ in 0..NOTCHES {
        let wider = view.zoomed(ZoomStep::Out, 0, extent);
        if covers(&view) || wider == view {
            break;
        }
        view = wider;
    }
    view
}

/// `points`, ou zéro s'ils ne sont pas un nombre fini : gardés, ils
/// empoisonneraient le défilement des pistes pour toutes les images.
fn finite(points: f32) -> f32 {
    if points.is_finite() { points } else { 0.0 }
}
