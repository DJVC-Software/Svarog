//! La carte « Habillage » d'un titre (SV-423) : le corps, l'ombre,
//! l'interligne et la marge du fond, glissés ; « Réinitialiser » rend un
//! titre de 64 pixels sans ombre, sans interligne ni marge.

use super::super::dial::{Asked, Held, Member, Panel, member, section};
use crate::domain::Knobs;

/// Les cinq membres, dans l'ordre de [`read`] et de [`write`].
const MEMBERS: [Member; 5] = [
    member("Corps", "px", 0.5),
    member("Ombre X", "px", 0.25),
    member("Ombre Y", "px", 0.25),
    member("Interligne", "px", 0.5),
    member("Marge du fond", "px", 0.5),
];

/// Les bornes de la fenêtre, en pixels : au-delà, un titre sort de
/// l'image de tout format courant.
const SIZE: (i32, i32) = (8, 400);
const OFFSET: (i32, i32) = (-50, 50);
const SPACE: (i32, i32) = (0, 200);

const PANEL: Panel<Knobs> = Panel {
    title: "Habillage",
    members: &MEMBERS,
    neutral: Knobs::NEUTRAL,
    read,
    write,
    more: None,
};

/// La carte de `held` ; les réglages qu'un geste fini demande.
pub(super) fn show(ui: &mut egui::Ui, held: &Held<'_, Knobs>) -> Option<Knobs> {
    // Sans images clés : la colonne qui les pose n'est pas montrée.
    match section(ui, &PANEL, held)? {
        Asked::Value(knobs) => Some(knobs),
        Asked::Key(..) => None,
    }
}

fn read(knobs: Knobs, rank: usize) -> i32 {
    match rank {
        0 => i32::from(knobs.size),
        1 => i32::from(knobs.shadow_x),
        2 => i32::from(knobs.shadow_y),
        3 => i32::from(knobs.line_spacing),
        _ => i32::from(knobs.box_padding),
    }
}

fn write(knobs: Knobs, rank: usize, value: i32) -> Knobs {
    let mut changed = knobs;
    match rank {
        0 => changed.size = unsigned(value, SIZE),
        1 => changed.shadow_x = signed(value, OFFSET),
        2 => changed.shadow_y = signed(value, OFFSET),
        3 => changed.line_spacing = unsigned(value, SPACE),
        _ => changed.box_padding = unsigned(value, SPACE),
    }
    changed
}

/// `value` ramené dans `bounds`, positives et sous `u16::MAX`.
fn unsigned(value: i32, (min, max): (i32, i32)) -> u16 {
    u16::try_from(value.clamp(min, max)).unwrap_or_default()
}

/// `value` ramené dans `bounds`, dans `i16`.
fn signed(value: i32, (min, max): (i32, i32)) -> i16 {
    i16::try_from(value.clamp(min, max)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_member_is_read_where_it_is_written() {
        for rank in 0..MEMBERS.len() {
            let written = write(Knobs::NEUTRAL, rank, 12);
            assert_eq!(read(written, rank), 12, "{rank}");
        }
    }

    #[test]
    fn a_member_beyond_its_bounds_stops_at_the_bound() {
        assert_eq!(write(Knobs::NEUTRAL, 0, 2).size, 8);
        assert_eq!(write(Knobs::NEUTRAL, 1, -900).shadow_x, -50);
        assert_eq!(write(Knobs::NEUTRAL, 4, -3).box_padding, 0);
    }
}
