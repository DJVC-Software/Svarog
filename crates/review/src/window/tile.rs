//! Le pavé d'un clip ou d'un calque (SV-395) : son fond, puis, par-dessus
//! ce qu'il montre de son média, son nom sur une pastille sombre et son
//! bord.
//!
//! **Le nom reste lisible sur une image.** Posé à même la bande d'images,
//! un texte blanc disparaît sur un ciel clair : la pastille sombre derrière
//! lui le garde lisible quoi que l'image montre, comme `CapCut` le fait. Un
//! pavé commencé avant la vue garde son nom au bord gauche de ce qui en
//! est montré.
//!
//! **Le nom passe après les hachures du fondu qui l'ouvre** : posé dessous,
//! il était barré par elles, et un clip ne se lisait plus qu'une fois le
//! fondu fini ([`named_from`]).
//!
//! **Le clip choisi prend l'accent**, son bord sur deux points et la
//! pastille de son nom : la teinte de ce qu'on choisit sur tout le poste
//! (`look/theme.rs`). Le bord seul se perdait sur une bande d'images. Les autres ont un bord
//! fin, d'un ton plus clair que leur fond, qui sépare deux clips voisins de
//! même nature.

use egui::{Color32, CornerRadius, FontId, Painter, Rect, Stroke, StrokeKind, pos2, vec2};
use svarog_timeline::{TimeRange, Timecode, TrackKind};

use super::timeline::PAD;
use crate::look::ACCENT;

/// Les coins d'un pavé.
const ROUND: u8 = 4;
/// Le fond de la pastille du nom.
const PILL: Color32 = Color32::from_black_alpha(165);
/// Le texte sur l'accent, celui des boutons primaires (`window/style.rs`).
const INK: Color32 = Color32::from_rgb(8, 38, 27);
/// Le bord du clip choisi.
pub(super) const CHOSEN: Stroke = Stroke {
    width: 2.0,
    color: ACCENT,
};

/// Le fond du pavé `rect`.
pub(super) fn body(painter: &Painter, rect: Rect, fill: Color32) {
    painter.rect_filled(rect, CornerRadius::same(ROUND), fill);
}

/// Le nom `label` sur sa pastille, au bord gauche de ce que `shown` montre
/// du pavé `rect`, puis le bord `edge`.
pub(super) fn finish(painter: &Painter, (rect, shown): (Rect, Rect), label: &str, edge: Stroke) {
    let font = FontId::proportional(11.5);
    let chosen = edge == CHOSEN;
    let (ink, back) = if chosen {
        (INK, ACCENT)
    } else {
        (Color32::WHITE, PILL)
    };
    let galley = painter.layout_no_wrap(label.to_owned(), font, ink);
    let from = pos2(rect.left().max(shown.left()) + PAD, rect.top() + 3.0);
    let room = (rect.right() - from.x - PAD).max(0.0);
    let size = vec2(galley.size().x.min(room) + 2.0 * PAD, galley.size().y + 2.0);
    let pill = Rect::from_min_size(from - vec2(PAD / 2.0, 0.0), size);
    if room > 0.0 {
        let clipped = painter.with_clip_rect(painter.clip_rect().intersect(pill));
        clipped.rect_filled(pill, CornerRadius::same(3), back);
        clipped.galley(pill.min + vec2(PAD, 1.0), galley, ink);
    }
    painter.rect_stroke(rect, CornerRadius::same(ROUND), edge, StrokeKind::Inside);
}

/// Le bord fin d'un pavé qu'on n'a pas choisi, d'un ton plus clair que son
/// fond `fill`.
pub(super) fn rim(fill: Color32) -> Stroke {
    let lighter = |channel: u8| channel.saturating_add(48);
    Stroke::new(
        1.0,
        Color32::from_rgb(lighter(fill.r()), lighter(fill.g()), lighter(fill.b())),
    )
}

/// La teinte des pavés d'une piste, et de son repère dans la colonne des
/// noms, selon sa nature : le bleu de l'image, le vert du son, voisin de
/// l'accent, l'ambre du texte, le violet des sous-titres.
pub(super) const fn fill(kind: TrackKind) -> Color32 {
    match kind {
        TrackKind::Video => Color32::from_rgb(46, 84, 140),
        TrackKind::Audio => Color32::from_rgb(30, 98, 70),
        TrackKind::Text => Color32::from_rgb(138, 100, 42),
        TrackKind::Subtitle => Color32::from_rgb(104, 78, 136),
    }
}

/// L'instant d'où le nom d'un clip qui commence à `start` se lit : la fin
/// la plus tardive des emprises de `fades` qui couvrent `start`, ou `start`
/// si aucune ne le couvre.
pub(super) fn named_from(fades: impl IntoIterator<Item = TimeRange>, start: Timecode) -> Timecode {
    fades
        .into_iter()
        .filter(|fade| fade.start() <= start && start < fade.end())
        .map(|fade| fade.end())
        .fold(start, Timecode::max)
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{Error, TimeRange, Timecode};

    use super::named_from;

    fn at(seconds: i64) -> Result<Timecode, Error> {
        Timecode::new(seconds, 1)
    }

    fn span(start: i64, duration: i64) -> Result<TimeRange, Error> {
        TimeRange::new(at(start)?, at(duration)?)
    }

    #[test]
    fn the_name_of_a_clip_opened_by_a_fade_starts_where_the_fade_ends() -> Result<(), Error> {
        assert_eq!(named_from([span(4, 2)?], at(5)?), at(6)?);
        Ok(())
    }

    #[test]
    fn a_fade_that_does_not_cover_the_start_leaves_the_name_at_the_start() -> Result<(), Error> {
        assert_eq!(named_from([span(1, 2)?, span(5, 1)?], at(4)?), at(4)?);
        assert_eq!(named_from([span(2, 2)?], at(4)?), at(4)?);
        Ok(())
    }
}
