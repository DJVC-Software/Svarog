//! La carte « Mouvement » de l'inspecteur d'un clip vidéo (SV-431) : un
//! punch ou un tremblement ajouté à la tête de lecture, puis la liste de
//! ceux du clip, chacun sa force et son retrait, et la pulsation s'il y en
//! a une.
//!
//! **Chaque geste envoie les mouvements entiers** par un seul `set_clip`
//! (`domain/edit/look.rs`) : un pas d'historique par clic. La force se
//! règle par crans, `−` et `+`, plutôt que glissée : la liste se relit de
//! la scène à chaque image, et une valeur glissée sans réponse reviendrait
//! sous le pointeur.
//!
//! Les instants sont ceux de la piste, comme le serveur les garde : un
//! punch posé sur un temps fort y reste si le clip bouge.

use egui::{Button, RichText, Ui};
use svarog_timeline::{Level, Motion, Punch, Shake, Timecode};

use super::super::style::MUTED;
use super::fold::fold;
use crate::domain::{Edit, ItemId, Scene, shown_seconds};

/// La force d'un punch ajouté, celle des épisodes, en centièmes.
const PUNCH: i32 = 14;
/// La force d'un tremblement ajouté.
const SHAKE: i32 = 40;
/// Le cran d'un clic sur `−` ou `+`.
const STEP: i32 = 2;

/// Le clip que la carte montre.
pub(super) struct Moving<'a> {
    pub(super) clip: &'a ItemId,
    pub(super) motion: &'a Motion,
    /// L'instant de la piste où un ajout se pose.
    pub(super) playhead: Timecode,
    /// Vrai si une écriture peut partir.
    pub(super) open: bool,
}

/// La carte ; l'écriture qu'un clic demande.
pub(super) fn show(ui: &mut Ui, scene: &Scene, moving: &Moving<'_>) -> Option<Edit> {
    fold(ui, "Mouvement", |ui| {
        let mut wanted = moving.motion.clone();
        let added = adders(ui, &mut wanted, moving);
        let changed = rows(ui, &mut wanted, moving.open);
        if !(added || changed) {
            return None;
        }
        wanted.punch.sort_by_key(|punch| punch.at);
        wanted.shake.sort_by_key(|shake| shake.at);
        Edit::motion(scene, moving.clip, wanted)
    })
}

/// Les deux boutons d'ajout ; vrai si l'un a ajouté à `wanted`.
fn adders(ui: &mut Ui, wanted: &mut Motion, moving: &Moving<'_>) -> bool {
    let at = moving.playhead;
    ui.horizontal(|ui| {
        let punch = ui.add_enabled(moving.open, Button::new("+ Punch"));
        let shake = ui.add_enabled(moving.open, Button::new("+ Tremblement"));
        if punch.clicked()
            && let Ok(strength) = Level::new(PUNCH)
        {
            wanted.punch.push(Punch { at, strength });
        }
        if shake.clicked()
            && let (Ok(duration), Ok(strength)) = (Timecode::new(1, 2), Level::new(SHAKE))
        {
            wanted.shake.push(Shake {
                at,
                duration,
                strength,
            });
        }
        punch.clicked() || shake.clicked()
    })
    .inner
}

/// Une ligne par punch, par tremblement, et pour la pulsation ; vrai si
/// l'une a changé `wanted`.
fn rows(ui: &mut Ui, wanted: &mut Motion, open: bool) -> bool {
    if wanted.punch.is_empty() && wanted.shake.is_empty() && wanted.pulse.is_none() {
        ui.label(RichText::new("Aucun mouvement").color(MUTED));
        return false;
    }
    let mut changed = false;
    wanted.punch.retain_mut(|punch| {
        let (kept, moved) = row(
            ui,
            &format!("Punch {}", punch.at),
            &mut punch.strength,
            open,
        );
        changed |= moved || !kept;
        kept
    });
    wanted.shake.retain_mut(|shake| {
        let name = format!(
            "Tremblement {} · {} s",
            shake.at,
            shown_seconds(shake.duration)
        );
        let (kept, moved) = row(ui, &name, &mut shake.strength, open);
        changed |= moved || !kept;
        kept
    });
    if let Some(pulse) = &mut wanted.pulse {
        let name = format!("Pulsation · {} temps", pulse.at.len());
        let (kept, moved) = row(ui, &name, &mut pulse.strength, open);
        changed |= moved || !kept;
        if !kept {
            wanted.pulse = None;
        }
    }
    changed
}

/// La ligne `name`, la force `strength` et ses crans, et le retrait ;
/// (gardée, force changée).
fn row(ui: &mut Ui, name: &str, strength: &mut Level<1, 100>, open: bool) -> (bool, bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).color(MUTED));
        let less = ui.add_enabled(open, Button::new("−").small()).clicked();
        ui.label(format!("{} %", strength.value()));
        let more = ui.add_enabled(open, Button::new("+").small()).clicked();
        let removed = ui.add_enabled(open, Button::new("×").small()).clicked();
        let step = if less { -STEP } else { STEP };
        let moved = (less || more)
            && Level::new(strength.value() + step)
                .map(|next| *strength = next)
                .is_ok();
        (!removed, moved)
    })
    .inner
}
