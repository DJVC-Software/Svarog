//! Le panneau « Texte » (SV-426), sous son onglet du panneau de gauche :
//! les modèles de style en vignettes dessinées dans leur vrai style. Un
//! clic pose un texte à la tête de lecture, une vignette glissée le pose
//! à l'instant où elle est lâchée sur la timeline (`timeline/drop.rs`).
//!
//! **Sans piste de titres, la fenêtre en ajoute une d'abord** : un
//! `add_track` part, et le texte attend la scène relue pour partir à son
//! tour, comme un fichier de la bibliothèque attend son import
//! (`shelving.rs`). Si la piste n'apparaît pas, le texte est oublié
//! plutôt que de redemander une piste à chaque image.

use egui::{Color32, DragAndDrop, Id, LayerId, Order, Response, RichText, Ui, vec2};
use svarog_timeline::{TextPreset, Timecode, TrackKind};

pub(super) mod kept;

use super::inspector::text::thumb;
use super::style::MUTED;
use super::{Ask, Window};
use crate::domain::{Call, Edit, Phase, Styling};
use crate::look;

/// Le titre de l'onglet.
pub(super) const TEXT: &str = "Textes";

/// L'onglet, et le texte qui attend sa piste.
#[derive(Debug, Default)]
pub(super) struct Letters {
    /// Vrai si le panneau « Texte » est montré.
    pub(super) open: bool,
    /// Le texte demandé et son instant, et vrai si sa piste a déjà été
    /// demandée.
    pending: Option<(Letter, Timecode, bool)>,
}

/// Ce qu'un texte demandé pose : un modèle du panneau, ou les mots d'un
/// résultat du fil Générer (SV-473).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Letter {
    Preset(TextPreset),
    Words(String),
}

/// Une vignette glissée : le modèle qu'elle porte.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lifted(pub(super) TextPreset);

/// Le panneau, ses préréglages gardés `kept` (SV-473) sous les modèles,
/// à poser sur `titles` titres choisis, et ce que son dernier clic
/// demande.
pub(super) fn show(ui: &mut Ui, kept: &[Styling], titles: usize) -> Option<Ask> {
    ui.label(
        RichText::new(
            "Clique sur un modèle pour le poser à la tête de lecture, ou glisse-le sur la timeline.",
        )
        .color(MUTED),
    );
    ui.add_space(8.0);
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for preset in TextPreset::ALL {
            let tile = thumb::tile(ui, preset);
            lift(ui, &tile, preset);
            if tile.clicked() {
                asked = Some(Ask::Letter(preset, None));
            }
        }
    });
    kept::show(ui, kept, titles).or(asked)
}

/// La vignette `tile` de `preset` prise : son modèle part avec le glissé,
/// et un « Aa » suit le pointeur tant qu'il dure.
fn lift(ui: &Ui, tile: &Response, preset: TextPreset) {
    tile.dnd_set_drag_payload(Lifted(preset));
    if !tile.dragged() {
        return;
    }
    let Some(at) = ui.ctx().pointer_interact_pos() else {
        return;
    };
    let painter = ui
        .ctx()
        .layer_painter(LayerId::new(Order::Tooltip, Id::new("texte porté")));
    let rect = egui::Rect::from_min_size(at + vec2(14.0, 6.0), vec2(36.0, 24.0));
    painter.rect_filled(rect, 4.0, Color32::from_rgb(20, 70, 50));
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Aa",
        egui::FontId::proportional(14.0),
        Color32::WHITE,
    );
}

/// Vrai si une vignette est portée.
pub(super) fn carried(ui: &Ui) -> bool {
    DragAndDrop::has_payload_of_type::<Lifted>(ui.ctx())
}

impl Window {
    /// Le texte de `preset` demandé à `at`, ou à la tête de lecture.
    pub(super) fn letter(&mut self, preset: TextPreset, at: Option<Timecode>) {
        let at = at.unwrap_or(self.sight.playhead);
        self.letters.pending = Some((Letter::Preset(preset), at, false));
    }

    /// Les mots `words` d'un résultat du fil posés en titre à la tête de
    /// lecture (SV-473).
    pub(super) fn letter_words(&mut self, words: String) {
        let at = self.sight.playhead;
        self.letters.pending = Some((Letter::Words(words), at, false));
    }

    /// L'écriture que le texte demandé attend : sa piste de titres si elle
    /// manque, puis le texte ; `None` tant qu'un appel est en vol.
    pub(super) fn lettering(&mut self, ctx: &egui::Context) -> Option<Call> {
        let (letter, at, asked) = self.letters.pending.clone()?;
        let Phase::Attached(desk) = self.review.phase() else {
            return None;
        };
        if desk.busy() || self.hand.holding() {
            return None;
        }
        let scene = desk.scene();
        let titled = scene
            .lanes()
            .iter()
            .any(|lane| lane.kind == TrackKind::Text);
        if !titled {
            self.letters.pending = (!asked).then_some((letter, at, true));
            let edit = Edit::add_track(scene, TrackKind::Text);
            return if asked {
                None
            } else {
                self.review.propose(edit?)
            };
        }
        self.letters.pending = None;
        let family = look::family(ctx)?;
        let edit = match letter {
            Letter::Preset(preset) => Edit::letter(scene, at, family, preset)?,
            Letter::Words(words) => Edit::words(scene, at, family, words)?,
        };
        self.review.propose(edit)
    }
}
