//! Les points d'entrée et de sortie (SV-466), comme dans Premiere ou
//! Resolve : I pose l'entrée à la tête de lecture, O la sortie, Alt+X les
//! efface ; Maj+I et Maj+O y mènent la tête de lecture. Entre les deux,
//! `'` extrait : l'intervalle part de chaque piste non verrouillée, trou
//! refermé. Q et W raccourcissent jusqu'à la tête de lecture, depuis la
//! coupe précédente ou jusqu'à la suivante (`domain/edit/span.rs`).
//!
//! **Les points sont à la fenêtre, pas au serveur**, comme la tête de
//! lecture : les poser n'appelle rien. Ils se montrent sur la règle, une
//! bande d'accent entre deux crochets.
//!
//! **Après une extraction**, la tête de lecture va où l'intervalle
//! commençait, là où ce qui suivait vient d'avancer, et les points
//! s'effacent : ils nommaient ce qui n'est plus là.
//!
//! **Maj d'abord**, comme pour les flèches (`keys.rs`) : egui tient I pour
//! pressée sous Maj aussi. **Rien sous un champ de texte**, où les lettres
//! s'écrivent ; aucune écriture pendant un appel en vol ou un geste tenu.

use egui::{Color32, InputState, Key, Modifiers, Rangef, Rect, Stroke, Ui};
use svarog_timeline::Timecode;

use super::timeline::{Canvas, RULER, Sight};
use crate::domain::{Edit, Scene, Toward};
use crate::look::ACCENT;

/// Les points d'entrée et de sortie, chacun posé ou non.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Points {
    pub(super) start: Option<Timecode>,
    pub(super) end: Option<Timecode>,
}

impl Points {
    /// L'intervalle de l'entrée à la sortie, si les deux sont posés dans
    /// cet ordre.
    pub(super) fn span(self) -> Option<(Timecode, Timecode)> {
        let (start, end) = (self.start?, self.end?);
        (start < end).then_some((start, end))
    }
}

/// Ce qu'une touche des points demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    /// Poser l'entrée à la tête de lecture.
    SetStart,
    /// Poser la sortie à la tête de lecture.
    SetEnd,
    /// Effacer les deux.
    Clear,
    /// Mener la tête de lecture à l'entrée.
    GoStart,
    /// Mener la tête de lecture à la sortie.
    GoEnd,
    /// Extraire de l'entrée à la sortie.
    Extract,
    /// Raccourcir jusqu'à la tête de lecture, d'un côté.
    Trim(Toward),
}

/// La touche des points pressée pendant l'image, menée sur `sight` ; et
/// l'écriture qu'elle demande, si `free`.
pub(super) fn keyed(ui: &Ui, scene: &Scene, sight: &mut Sight, free: bool) -> Option<Edit> {
    if ui.ctx().text_edit_focused() {
        return None;
    }
    let mark = ui.ctx().input_mut(pressed)?;
    act(scene, sight, mark, free)
}

/// Ce que `mark` fait de `sight` dans `scene` ; l'écriture qu'il demande,
/// si `free`. Le menu Montage passe par ici aussi.
pub(super) fn act(scene: &Scene, sight: &mut Sight, mark: Mark, free: bool) -> Option<Edit> {
    let points = &mut sight.points;
    match mark {
        Mark::SetStart => points.start = Some(sight.playhead),
        Mark::SetEnd => points.end = Some(sight.playhead),
        Mark::Clear => *points = Points::default(),
        Mark::GoStart => sight.playhead = points.start.unwrap_or(sight.playhead),
        Mark::GoEnd => sight.playhead = points.end.unwrap_or(sight.playhead),
        Mark::Extract | Mark::Trim(_) => return free.then(|| cut(scene, sight, mark))?,
    }
    None
}

/// L'extraction que `mark` demande ; la tête de lecture et les points
/// mis là où elle les laissera.
fn cut(scene: &Scene, sight: &mut Sight, mark: Mark) -> Option<Edit> {
    let playhead = sight.playhead;
    let (edit, from) = if let Mark::Trim(toward) = mark {
        let from = match toward {
            Toward::Previous => scene.previous_cut(playhead)?,
            Toward::Next => playhead,
        };
        (Edit::trim_to(scene, playhead, toward)?, from)
    } else {
        let (start, end) = sight.points.span()?;
        (Edit::extract(start, end)?, start)
    };
    sight.playhead = from;
    sight.points = Points::default();
    Some(edit)
}

/// La touche des points pressée, prise ; `None` sans elle.
fn pressed(input: &mut InputState) -> Option<Mark> {
    let mut key = |modifiers, key| input.consume_key(modifiers, key);
    let mark = if key(Modifiers::SHIFT, Key::I) {
        Mark::GoStart
    } else if key(Modifiers::SHIFT, Key::O) {
        Mark::GoEnd
    } else if key(Modifiers::ALT, Key::X) {
        Mark::Clear
    } else if key(Modifiers::NONE, Key::I) {
        Mark::SetStart
    } else if key(Modifiers::NONE, Key::O) {
        Mark::SetEnd
    } else if key(Modifiers::NONE, Key::Quote) {
        Mark::Extract
    } else if key(Modifiers::NONE, Key::Q) {
        Mark::Trim(Toward::Previous)
    } else if key(Modifiers::NONE, Key::W) {
        Mark::Trim(Toward::Next)
    } else {
        return None;
    };
    Some(mark)
}

/// Les points de `points` sur la règle de `canvas` : une bande d'accent
/// entre eux, un crochet à chacun.
pub(super) fn show(ui: &Ui, canvas: &Canvas, points: Points) {
    let top = canvas.whole.top();
    let band = Rangef::new(top, top + RULER);
    let painter = ui.painter_at(canvas.area);
    let ink = Stroke::new(2.0, ACCENT);
    if let Some((start, end)) = points.span() {
        let zone = Rect::from_x_y_ranges(canvas.x(start)..=canvas.x(end), band);
        painter.rect_filled(zone, 0.0, ACCENT.gamma_multiply(0.18));
        let lanes = Rect::from_x_y_ranges(zone.x_range(), canvas.lanes.y_range());
        painter.rect_filled(lanes, 0.0, Color32::from_white_alpha(6));
    }
    let brackets = [(points.start, 1.0_f32), (points.end, -1.0)];
    for (at, toward) in brackets {
        let Some(at) = at else { continue };
        let x = canvas.x(at);
        painter.vline(x, band, ink);
        for y in [band.min + 1.0, band.max - 1.0] {
            painter.hline(x..=x + toward * 5.0, y, ink);
        }
    }
}
