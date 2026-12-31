//! Ce que « Couper les silences » montre sur la timeline (SV-429) : chaque
//! coupe proposée en rouge sur toute la hauteur des pistes — `extract` la
//! retirera de chacune —, pleine si elle est cochée, en simple contour si
//! le propriétaire l'a décochée pour la garder.
//!
//! **Les choix tiennent dans la mémoire d'egui**, comme la sonie cible de
//! « Normaliser » (`inspector/leveling.rs`) : le niveau, la durée
//! minimale et les coupes décochées, pour le clip demandé ; la carte de
//! l'inspecteur les change (`inspector/hush.rs`), la timeline les lit.
//! Rien ne s'écrit avant « Appliquer ».

use egui::{Color32, Context, Id, Rect, Stroke, StrokeKind, Ui};
use svarog_timeline::{TimeRange, Timecode};

use super::timeline::Canvas;
use crate::domain::{Hushed, ItemId, LEVELS, Proposal, Scene, Subtitles, proposals};

/// Le rouge d'une coupe proposée : celui de la tête de lecture, plus
/// sourd, pour que la tête se lise encore par-dessus.
const CUT: Color32 = Color32::from_rgb(214, 64, 52);
/// La durée minimale d'un silence à l'ouverture, en dixièmes de seconde.
const SHORTEST: u16 = 5;

/// Les choix du propriétaire pour la proposition d'un clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Picks {
    /// Le clip dont ils sont.
    pub(super) clip: ItemId,
    /// Le niveau du silence demandé, en dBFS.
    pub(super) level: i16,
    /// La durée minimale d'un silence, en dixièmes de seconde.
    pub(super) shortest: u16,
    /// Le début des coupes décochées, gardées.
    pub(super) kept: Vec<Timecode>,
}

impl Picks {
    /// Les choix tenus pour `clip`, ceux d'ouverture s'ils sont d'un autre ;
    /// le niveau suit d'un clip à l'autre.
    pub(super) fn of(ctx: &Context, clip: &ItemId) -> Self {
        let held: Option<Self> = ctx.data(|data| data.get_temp(id()));
        match held {
            Some(held) if held.clip == *clip => held,
            held => Self {
                clip: clip.clone(),
                level: held.map_or(LEVELS[0], |held| held.level),
                shortest: SHORTEST,
                kept: Vec::new(),
            },
        }
    }

    /// Gardés jusqu'à l'image suivante.
    pub(super) fn keep(self, ctx: &Context) {
        ctx.data_mut(|data| data.insert_temp(id(), self));
    }

    /// La durée minimale, en temps.
    pub(super) fn shortest(&self) -> Timecode {
        Timecode::new(i64::from(self.shortest), 10).unwrap_or(Timecode::ZERO)
    }

    /// Vrai si la coupe `proposal` part avec « Appliquer ».
    pub(super) fn cuts(&self, proposal: &Proposal) -> bool {
        !self.kept.contains(&proposal.span.start())
    }
}

/// Les silences demandés et les sous-titres lus, d'où sortent les coupes.
pub(super) type Offer<'a> = (Option<&'a Hushed>, Option<&'a Subtitles>);

/// Les coupes que `offer` propose sur `scene`, et chacune cochée ou non ;
/// aucune sans silences demandés.
fn marks(ctx: &Context, scene: &Scene, (hushed, subtitles): Offer<'_>) -> Vec<(TimeRange, bool)> {
    let Some(hushed) = hushed else {
        return Vec::new();
    };
    let picks = Picks::of(ctx, &hushed.clip);
    proposals(scene, hushed, subtitles, picks.shortest())
        .iter()
        .map(|proposal| (proposal.span, picks.cuts(proposal)))
        .collect()
}

/// Les coupes que `offer` propose sur `scene`, sur la bande des pistes de
/// `canvas` : pleines si cochées, leur seul contour si gardées.
pub(super) fn show(ui: &Ui, canvas: &Canvas, scene: &Scene, offer: Offer<'_>) {
    let marks = marks(ui.ctx(), scene, offer);
    let band = canvas.lanes.y_range();
    let shown = Rect::from_x_y_ranges(canvas.area.x_range(), band);
    let painter = ui.painter_at(shown);
    for (span, cut) in &marks {
        let rect = canvas.over(*span, band);
        if *cut {
            painter.rect_filled(rect, 0.0, CUT.gamma_multiply(0.45));
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.5, CUT), StrokeKind::Inside);
    }
}

fn id() -> Id {
    Id::new("couper-les-silences")
}
