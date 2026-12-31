//! La section « Couleur » de l'inspecteur d'un clip vidéo (SV-397) :
//! luminosité, contraste, saturation, gamma et température, réglés comme
//! toute section glissée (`dial.rs`). Les rapports se montrent en
//! centièmes, comme le serveur les prend : 100 % est l'image telle
//! quelle.

use svarog_timeline::ColorGrade;

use super::dial::{Asked, Held, Member, Panel, clamped, member, section};
use crate::domain::{Edit, Scene};

/// Les cinq membres, dans l'ordre où l'inspecteur les montre et où
/// [`read`] et [`write`] les rangent.
const MEMBERS: [Member; 5] = [
    member("Luminosité", "", 0.5),
    member("Contraste", "%", 1.0),
    member("Saturation", "%", 1.0),
    member("Gamma", "%", 1.0),
    member("Température", "K", 20.0),
];

/// La section, et comment elle lit et écrit une correction.
const PANEL: Panel<ColorGrade> = Panel {
    title: "Couleur",
    members: &MEMBERS,
    neutral: ColorGrade::NEUTRAL,
    read,
    write,
    more: None,
};

/// La section de `held` ; l'écriture qu'un geste fini demande.
pub(super) fn show(ui: &mut egui::Ui, scene: &Scene, held: &Held<'_, ColorGrade>) -> Option<Edit> {
    // La couleur n'a pas de colonne d'images clés : seule une valeur vient.
    let Asked::Value(wanted) = section(ui, &PANEL, held)? else {
        return None;
    };
    Edit::color(scene, held.clip, wanted)
}

/// Le membre de rang `rank` de `color`.
fn read(color: ColorGrade, rank: usize) -> i32 {
    match rank {
        0 => color.brightness.value(),
        1 => color.contrast.value(),
        2 => color.saturation.value(),
        3 => color.gamma.value(),
        _ => color.temperature.value(),
    }
}

/// `color` dont le membre de rang `rank` vaut `value`, borné.
fn write(color: ColorGrade, rank: usize, value: i32) -> ColorGrade {
    let mut changed = color;
    match rank {
        0 => changed.brightness = clamped(value),
        1 => changed.contrast = clamped(value),
        2 => changed.saturation = clamped(value),
        3 => changed.gamma = clamped(value),
        _ => changed.temperature = clamped(value),
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_member_is_read_where_it_is_written() {
        // Dans les bornes de chacun, et différent de chaque neutre.
        for (rank, value) in [90, 90, 90, 90, 3_000].into_iter().enumerate() {
            let written = write(ColorGrade::NEUTRAL, rank, value);
            assert_eq!(read(written, rank), value, "{rank}");
        }
    }

    #[test]
    fn a_temperature_beyond_its_bounds_stops_at_the_bound() {
        assert_eq!(
            write(ColorGrade::NEUTRAL, 4, 90_000).temperature.value(),
            40_000
        );
        assert_eq!(write(ColorGrade::NEUTRAL, 3, 0).gamma.value(), 10);
    }
}
