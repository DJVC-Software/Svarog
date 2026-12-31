//! La carte « Masque » de l'inspecteur d'un clip vidéo (SV-447) : la
//! forme, rectangle ou ellipse, l'inversion, puis le centre, la taille et
//! le contour adouci, glissés et animés comme la transformation
//! (`transform.rs`, SV-422) : ◀ ◆ ▶ pour chaque mesure.
//!
//! **Sans forme, il n'y a pas de masque** : les mesures se montrent à
//! leur défaut, et choisir une forme pose le masque centré.
//! « Réinitialiser » le retire, en un pas. Sur le moniteur, sa poignée
//! le déplace (`monitor/veil.rs`).

use egui::{Button, Ui};
use svarog_timeline::{Error, Level, Mask, Shape, Share, Timecode};

use super::super::Ask;
use super::clip::{Clip, inside};
use super::column;
use super::dial::{Asked, Held, Member, Panel, member, section};
use super::keying::{Gesture, Mark};
use super::transform::{mark, neighbour};
use crate::domain::Edit;

/// Les cinq mesures, dans l'ordre de [`Mask::shares`].
const MEMBERS: [Member; 5] = [
    member("Centre X", "%", 0.25),
    member("Centre Y", "%", 0.25),
    member("Largeur", "%", 0.25),
    member("Hauteur", "%", 0.25),
    member("Contour adouci", "%", 0.5),
];

/// Ce que la carte montre et demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Veil {
    levels: [i32; 5],
    shape: Option<Shape>,
    invert: bool,
}

/// La carte, et comment elle lit et écrit ses mesures.
const PANEL: Panel<Veil> = Panel {
    title: "Masque",
    members: &MEMBERS,
    neutral: Veil {
        levels: [50, 50, 50, 50, 0],
        shape: None,
        invert: false,
    },
    read,
    write,
    more: Some(shape_row),
};

/// La carte du clip vidéo `clip`, réglable si `open` ; ce qu'un geste y
/// demande.
pub(super) fn card(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Ask> {
    let block = clip.block;
    let mask = block.video_effects.as_ref()?.mask.as_ref();
    let offset = inside(clip.playhead, block.span);
    let marks: Vec<Mark> = (0..MEMBERS.len())
        .map(|rank| mark(&instants(mask, rank), offset))
        .collect();
    let held = Held {
        clip: &block.id,
        value: sampled(mask, offset),
        open,
        marks: if mask.is_some() { &marks } else { &[] },
    };
    let wanted = match section(ui, &PANEL, &held)? {
        Asked::Value(veil) => adjusted(mask, offset, veil),
        Asked::Key(rank, Gesture::Toggle) => toggled(mask, rank, offset).ok()?,
        Asked::Key(rank, gesture) => {
            let to = neighbour(&instants(mask, rank), offset, gesture)?;
            return block.span.start().checked_add(to).ok().map(Ask::Seek);
        }
    };
    Edit::mask(clip.scene, &block.id, wanted).map(Ask::Write)
}

/// Ce que la carte montre de `mask` à `offset`.
fn sampled(mask: Option<&Mask>, offset: Timecode) -> Veil {
    let Some(mask) = mask else {
        return PANEL.neutral;
    };
    let mut levels = PANEL.neutral.levels;
    for (slot, share) in levels.iter_mut().zip(mask.shares()) {
        *slot = share.at(offset).map_or(*slot, Level::value);
    }
    Veil {
        levels,
        shape: Some(mask.shape),
        invert: mask.invert,
    }
}

/// Les instants des images clés de la mesure de rang `rank`.
fn instants(mask: Option<&Mask>, rank: usize) -> Vec<Timecode> {
    let share = mask.and_then(|mask| mask.shares().get(rank).copied());
    share.map_or_else(Vec::new, |share| {
        share.keys().iter().map(|key| key.at).collect()
    })
}

/// Le masque que `wanted` demande de `mask` à `offset` : chaque mesure
/// changée écrite à l'instant, image clé comprise pour une mesure animée ;
/// aucun sans forme.
fn adjusted(mask: Option<&Mask>, offset: Timecode, wanted: Veil) -> Option<Mask> {
    let shape = wanted.shape?;
    let now = sampled(mask, offset);
    let mut changed = mask.cloned().unwrap_or_else(|| Mask::centered(shape));
    changed.shape = shape;
    changed.invert = wanted.invert;
    for (rank, (want, was)) in wanted.levels.iter().zip(now.levels).enumerate() {
        if *want == was {
            continue;
        }
        if let (Ok(level), Some(slot)) = (Level::new(*want), slot_mut(&mut changed, rank)) {
            *slot = slot.set_at(offset, level);
        }
    }
    Some(changed)
}

/// La mesure de rang `rank` de `mask`, à écrire.
fn slot_mut(mask: &mut Mask, rank: usize) -> Option<&mut Share> {
    match rank {
        0 => Some(&mut mask.x),
        1 => Some(&mut mask.y),
        2 => Some(&mut mask.width),
        3 => Some(&mut mask.height),
        4 => Some(&mut mask.feather),
        _ => None,
    }
}

/// `mask`, l'image clé de la mesure de rang `rank` posée ou retirée à
/// `offset`.
fn toggled(mask: Option<&Mask>, rank: usize, offset: Timecode) -> Result<Option<Mask>, Error> {
    let mut changed = mask.cloned();
    if let Some(slot) = changed.as_mut().and_then(|mask| slot_mut(mask, rank)) {
        *slot = slot.toggled_at(offset)?;
    }
    Ok(changed)
}

/// La mesure de rang `rank`.
fn read(veil: Veil, rank: usize) -> i32 {
    veil.levels.get(rank).copied().unwrap_or_default()
}

/// `veil` dont la mesure de rang `rank` vaut `value`, bornée.
fn write(veil: Veil, rank: usize, value: i32) -> Veil {
    let mut changed = veil;
    if let Some(slot) = changed.levels.get_mut(rank) {
        *slot = value.clamp(0, 100);
    }
    changed
}

/// La ligne de la forme : rectangle, ellipse, et l'inversion.
fn shape_row(ui: &mut Ui, held: &Held<'_, Veil>) -> Option<Veil> {
    column::label(ui, "Forme");
    let value = held.value;
    // Les trois boutons passent à la ligne quand ils ne tiennent pas : en
    // DejaVu Sans, plus large que Cantarell, « Inverser » sortait de la
    // carte au panneau le plus étroit (SV-509).
    let asked = ui
        .horizontal_wrapped(|ui| {
            let mut asked = None;
            for (name, shape) in [("Rectangle", Shape::Rectangle), ("Ellipse", Shape::Ellipse)] {
                let button = Button::new(name).selected(value.shape == Some(shape));
                if ui.add_enabled(held.open, button).clicked() {
                    asked = Some(Veil {
                        shape: Some(shape),
                        ..value
                    });
                }
            }
            let inverted = Button::new("Inverser").selected(value.invert);
            let shaped = held.open && value.shape.is_some();
            if ui.add_enabled(shaped, inverted).clicked() {
                asked = Some(Veil {
                    invert: !value.invert,
                    ..value
                });
            }
            asked
        })
        .inner;
    ui.end_row();
    asked
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_shape_chosen_on_a_clip_without_mask_lays_the_centered_one() {
        let wanted = Veil {
            shape: Some(Shape::Ellipse),
            ..PANEL.neutral
        };
        let laid = adjusted(None, Timecode::ZERO, wanted);
        assert_eq!(laid, Some(Mask::centered(Shape::Ellipse)));
        assert_eq!(adjusted(None, Timecode::ZERO, PANEL.neutral), None);
    }

    #[test]
    fn each_share_is_toggled_where_its_keys_are_read() -> TestResult {
        let at = Timecode::new(1, 1)?;
        let mask = Mask::centered(Shape::Rectangle);
        for rank in 0..MEMBERS.len() {
            let keyed = toggled(Some(&mask), rank, at)?;
            assert_eq!(instants(keyed.as_ref(), rank), [at], "{rank}");
        }
        Ok(())
    }
}
