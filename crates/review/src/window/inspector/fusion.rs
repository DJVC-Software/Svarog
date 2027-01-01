//! Le menu « Fusion » de la carte Transformation (SV-521) : comment
//! l'image du clip se mêle aux pistes vidéo du dessous, sous les réglages
//! glissés, dont l'opacité qui dose le mélange.
//!
//! Un choix part en un seul `set_clip`, la transformation entière, le
//! reste tel quel. « Réinitialiser » ne touche que les réglages glissés :
//! le mode se remet à « Normal » par ce menu.

use egui::{ComboBox, Ui};
use svarog_timeline::{Blend, Transform};

use super::super::Ask;
use super::column;
use super::transform::Keyed;
use crate::domain::{Edit, Scene};

/// Chaque mode, son nom au fichier et son nom à l'écran, dans l'ordre du
/// menu.
const MODES: [(&str, &str); 8] = [
    ("normal", "Normal"),
    ("multiply", "Produit"),
    ("overlay", "Superposition"),
    ("screen", "Écran"),
    ("lighten", "Éclaircir"),
    ("darken", "Assombrir"),
    ("difference", "Différence"),
    ("soft_light", "Lumière douce"),
];

/// La ligne « Fusion » du clip de `keyed` ; l'écriture qu'un choix
/// demande.
pub(super) fn row(ui: &mut Ui, scene: &Scene, keyed: &Keyed<'_>) -> Option<Ask> {
    let now = keyed.transform.blend;
    let blend = column::grid(ui, ("fusion", keyed.clip), 2, |ui| {
        let chosen = menu(ui, now, keyed);
        ui.end_row();
        chosen
    })?;
    let wanted = Transform {
        blend,
        ..keyed.transform.clone()
    };
    Edit::transform(scene, keyed.clip, wanted).map(Ask::Write)
}

/// Le libellé puis le menu, nommé par lui pour qui le lit à la voix ;
/// le mode choisi s'il diffère de `now`.
fn menu(ui: &mut Ui, now: Blend, keyed: &Keyed<'_>) -> Option<Blend> {
    let named = column::label(ui, "Fusion");
    ui.add_enabled_ui(keyed.open, |ui| {
        let mut chosen = None;
        ComboBox::from_id_salt(("fusion", keyed.clip))
            .selected_text(title(now))
            // Les huit modes tiennent sans défiler : un mode caché sous
            // le bord de la liste ne se trouve pas.
            .height(f32::INFINITY)
            .show_ui(ui, |ui| {
                for (mode, (_, shown)) in Blend::ALL.into_iter().zip(MODES) {
                    let on = mode == now;
                    if ui.selectable_label(on, shown).clicked() && !on {
                        chosen = Some(mode);
                    }
                }
            })
            .response
            .labelled_by(named.id);
        chosen
    })
    .inner
}

/// Le nom de `blend` à l'écran.
fn title(blend: Blend) -> &'static str {
    entry(blend).1
}

/// Le nom au fichier et le nom à l'écran de `blend`.
fn entry(blend: Blend) -> (&'static str, &'static str) {
    Blend::ALL
        .iter()
        .zip(MODES)
        .find(|(mode, _)| **mode == blend)
        .map_or(MODES[0], |(_, entry)| entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_is_offered_under_its_file_name() -> Result<(), serde_json::Error> {
        for mode in Blend::ALL {
            assert_eq!(serde_json::to_value(mode)?, entry(mode).0, "{mode:?}");
        }
        Ok(())
    }
}
