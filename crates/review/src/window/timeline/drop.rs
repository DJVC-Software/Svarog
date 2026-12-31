//! Le lâcher d'un fichier de la bibliothèque sur la timeline (SV-393).
//!
//! **Le fichier n'est pas encore au projet** : son média n'a pas
//! d'identifiant tant que le serveur ne l'a pas importé, et le port des
//! médias de la liste (`grip/carry.rs`), qui écrit une insertion au
//! dépôt, ne sert pas. Le lâcher rend donc la piste et l'instant ; la
//! fenêtre importe le fichier, puis le pose là (`shelving.rs`).
//!
//! **Une vignette du panneau « Texte » se lâche de même** (SV-426) : son
//! texte va à la première piste de titres, quelle que soit la rangée
//! survolée, à la trame lâchée (`lettering.rs`).
//!
//! **Une vignette du panneau « Transitions » se lâche sur une coupe**
//! (SV-444, `joint.rs`).
//!
//! **L'instant est la trame sous le pointeur**, aimantée comme un clic
//! dans la règle. Un trait vertical le montre pendant le survol. Hors des
//! rangées des pistes, rien ne se lâche : egui oublie le fichier porté au
//! relâchement.

use egui::{DragAndDrop, Stroke, Ui};

use super::{Canvas, offset, on_frame};
use crate::domain::Scene;
use crate::look::ACCENT;
use crate::window::Ask;
use crate::window::shelves::Lifted;
use crate::window::{lanes, lettering, shapes};

/// Ce qu'un fichier de la bibliothèque porté au-dessus de `canvas`
/// demande : au relâchement sur une piste, sa pose à la trame sous le
/// pointeur ; avant, le trait qui la montre.
pub(super) fn show(ui: &Ui, scene: &Scene, canvas: &Canvas) -> Option<Ask> {
    if shapes::carried(ui) {
        return super::joint::show(ui, scene, canvas);
    }
    let ctx = ui.ctx();
    let lettered = lettering::carried(ui);
    if !lettered && !DragAndDrop::has_payload_of_type::<Lifted>(ctx) {
        return None;
    }
    let (released, at) = ui.input(|input| {
        let pointer = &input.pointer;
        (pointer.any_released(), pointer.interact_pos())
    });
    let at = at.filter(|at| canvas.area.x_range().contains(at.x))?;
    let track = lanes::under(canvas, scene, at.y)?;
    let instant = on_frame(scene, canvas, offset(at.x - canvas.area.left()))?;
    if !released {
        let x = canvas.x(instant);
        let stroke = Stroke::new(2.0, ACCENT);
        ui.painter_at(canvas.area)
            .vline(x, canvas.lanes.y_range(), stroke);
        return None;
    }
    if lettered {
        let lifted = DragAndDrop::take_payload::<lettering::Lifted>(ctx)?;
        return Some(Ask::Letter(lifted.0, Some(instant)));
    }
    let lifted = DragAndDrop::take_payload::<Lifted>(ctx)?;
    let place = Some((track.clone(), instant));
    Some(Ask::Shelve(lifted.path.clone(), lifted.shelf, place))
}
