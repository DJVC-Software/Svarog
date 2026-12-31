//! La carte « Effets audio » de l'inspecteur d'un clip (SV-414) :
//! égaliseur trois bandes, compresseur, réduction de bruit, réglés comme
//! toute section glissée (`dial.rs`), et la voix claire, une bascule.
//! Chaque changement part en un seul `set_clip { effects }`, l'objet
//! entier ; « Réinitialiser » les rend tous neutres, en un pas.

use egui::{Button, Ui};
use svarog_timeline::{ClipEffects, ClipSound};

use super::column;
use super::dial::{Asked, Held, Member, Panel, clamped, member, section};
use crate::domain::{Edit, Scene};

/// Le libellé de la bascule de la voix claire.
const CLEAR_VOICE: &str = "Voix claire";
/// Ce que son survol explique.
const CLEAR_HINT: &str = "Coupe le grondement sous 80 Hz et relève la présence vers 3 kHz";

/// Les cinq réglages glissés, dans l'ordre où l'inspecteur les montre et
/// où [`read`] et [`write`] les rangent : un décibel pour dix points sur
/// l'égaliseur, deux centièmes par point sur les forces.
const MEMBERS: [Member; 5] = [
    member("Graves", "dB", 0.1),
    member("Médiums", "dB", 0.1),
    member("Aigus", "dB", 0.1),
    member("Compression", "%", 0.5),
    member("Débruitage", "%", 0.5),
];

/// La carte, et comment elle lit et écrit des effets.
const PANEL: Panel<ClipEffects> = Panel {
    title: "Effets audio",
    members: &MEMBERS,
    neutral: ClipEffects::NEUTRAL,
    read,
    write,
    more: Some(clear_voice),
};

/// La carte de `held` ; l'écriture qu'un geste fini demande.
pub(super) fn show(ui: &mut Ui, scene: &Scene, held: &Held<'_, ClipEffects>) -> Option<Edit> {
    let Asked::Value(wanted) = section(ui, &PANEL, held)? else {
        return None;
    };
    Edit::sound(scene, held.clip, ClipSound::Effects(wanted))
}

/// La ligne de la voix claire : une bascule à l'accent quand elle est
/// mise ; les effets qu'un clic demande.
fn clear_voice(ui: &mut Ui, held: &Held<'_, ClipEffects>) -> Option<ClipEffects> {
    column::label(ui, CLEAR_VOICE);
    let on = held.value.clear_voice;
    let text = if on { "Activée" } else { "Désactivée" };
    let clicked = ui
        .add_enabled(
            held.open,
            Button::selectable(on, text).min_size([72.0, 18.0].into()),
        )
        .on_hover_text(CLEAR_HINT)
        .clicked();
    ui.end_row();
    clicked.then_some(ClipEffects {
        clear_voice: !on,
        ..held.value
    })
}

/// Le membre de rang `rank` de `effects`.
fn read(effects: ClipEffects, rank: usize) -> i32 {
    match rank {
        0 => effects.low.value(),
        1 => effects.mid.value(),
        2 => effects.high.value(),
        3 => effects.compress.value(),
        _ => effects.denoise.value(),
    }
}

/// `effects` dont le membre de rang `rank` vaut `value`, borné.
fn write(effects: ClipEffects, rank: usize, value: i32) -> ClipEffects {
    let mut changed = effects;
    match rank {
        0 => changed.low = clamped(value),
        1 => changed.mid = clamped(value),
        2 => changed.high = clamped(value),
        3 => changed.compress = clamped(value),
        _ => changed.denoise = clamped(value),
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_member_is_read_where_it_is_written() {
        for (rank, value) in [5, -4, 3, 60, 40].into_iter().enumerate() {
            let written = write(ClipEffects::NEUTRAL, rank, value);
            assert_eq!(read(written, rank), value, "{rank}");
        }
    }

    #[test]
    fn a_band_beyond_twelve_decibels_stops_at_the_bound() {
        assert_eq!(write(ClipEffects::NEUTRAL, 0, 30).low.value(), 12);
        assert_eq!(write(ClipEffects::NEUTRAL, 4, -5).denoise.value(), 0);
    }
}
