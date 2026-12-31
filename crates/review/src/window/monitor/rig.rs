//! Le geste du cadre sur le moniteur (SV-402) : un clip choisi sous la
//! tête de lecture se déplace, se met à l'échelle et tourne à la souris.
//!
//! **Rien ne part pendant le glissé** : seul le cadre suit le pointeur,
//! l'image reste celle que le serveur a rendue. Au relâchement, un seul
//! `set_clip { transform }`, la transformation entière
//! (`domain/edit/look.rs`), dont un membre animé prend l'image clé de la
//! tête de lecture (SV-422) ; Échap abandonne le geste, et rien ne part.
//!
//! **Le cadre relâché attend la réponse** : tant que l'appel est en vol,
//! il reste où le geste l'a laissé, puis la scène relue le remplace —
//! comme l'aperçu d'un geste de la timeline (`grip.rs`).
//!
//! **Pas de geste sur une piste verrouillée ni pendant un appel en vol**,
//! comme partout ailleurs : le cadre s'y montre sans se prendre.

use egui::{Key, Rect, Sense, Ui};
use svarog_timeline::{Pose, Timecode};

use super::handles::{self, area};
use super::outline::Outline;
use super::pull::Pull;
use super::stage::Stage;
use crate::domain::{Block, Edit, ItemId, Scene};

/// Le geste du cadre, gardé d'une image à l'autre.
#[derive(Debug, Default)]
pub(super) struct Rig {
    /// Le glissé en cours : le clip, le geste, la transformation qu'il
    /// demande à cette image.
    held: Option<(ItemId, Pull, Pose)>,
    /// La pose relâchée, tant que sa réponse n'est pas venue.
    pending: Option<(ItemId, Pose)>,
}

/// Le clip dont le moniteur montre le cadre.
pub(super) struct Framed<'a> {
    pub(super) scene: &'a Scene,
    pub(super) block: &'a Block,
    /// Vrai si le cadre se prend : piste ouverte, rien en vol, aucun
    /// geste tenu ailleurs.
    pub(super) open: bool,
    /// Vrai si un appel est en vol.
    pub(super) busy: bool,
    /// La tête de lecture, depuis le début du clip : l'instant dont le
    /// cadre montre la pose, et où un clip animé prend son image clé
    /// (SV-422).
    pub(super) offset: Timecode,
}

/// Où le cadre se pose : l'aire du moniteur que le pointeur parcourt, et
/// le cadre du projet dans l'image.
pub(super) type Place<'a> = (Rect, &'a Stage);

impl Rig {
    /// Le cadre de `framed` posé à `place` ; l'écriture que le relâchement
    /// demande.
    pub(super) fn show(&mut self, ui: &Ui, place: Place<'_>, framed: &Framed<'_>) -> Option<Edit> {
        let (room, stage) = place;
        if !framed.busy {
            self.pending = None;
        }
        let clip = &framed.block.id;
        if self.held.as_ref().is_some_and(|(held, ..)| held != clip) {
            self.held = None;
        }
        let sense = if framed.open {
            Sense::drag()
        } else {
            Sense::hover()
        };
        let response = ui.interact(room, area(ui), sense);
        if framed.open && response.drag_started() {
            let outline = Outline::of(self.shown(framed), stage);
            self.take(ui, (&outline, stage), framed);
        }
        let edit = self.follow(ui, stage, framed);
        let outline = Outline::of(self.shown(framed), stage);
        handles::paint(ui, &outline, framed.open || self.held.is_some());
        self.point(ui, (room, &outline), framed.open);
        edit
    }

    /// La pose que le cadre montre : celle du geste, ou celle relâchée
    /// qui attend sa réponse, ou celle de la scène à la tête de lecture.
    fn shown(&self, framed: &Framed<'_>) -> Pose {
        let block = framed.block;
        let held = self.held.as_ref().map(|(_, _, now)| *now);
        let pending = self.pending.as_ref().filter(|(clip, _)| *clip == block.id);
        held.or(pending.map(|(_, pose)| *pose))
            .unwrap_or_else(|| pose_at(block, framed.offset))
    }

    /// Le glissé commencé là où le bouton s'est enfoncé, s'il y a pris une
    /// poignée ou l'intérieur du cadre de `block`.
    fn take(&mut self, ui: &Ui, (outline, stage): (&Outline, &Stage), framed: &Framed<'_>) {
        let origin = ui.input(|input| input.pointer.press_origin());
        let Some((origin, grab)) = origin.and_then(|at| Some((at, outline.grab(at)?))) else {
            return;
        };
        let from = self.shown(framed);
        let pull = Pull {
            grab,
            from,
            start: stage.pixel_of(origin),
            center: stage.pixel_of(outline.center()),
        };
        self.held = Some((framed.block.id.clone(), pull, from));
    }

    /// Le glissé suit le pointeur ; Échap l'abandonne ; au relâchement,
    /// l'écriture de la transformation qu'il demande.
    fn follow(&mut self, ui: &Ui, stage: &Stage, framed: &Framed<'_>) -> Option<Edit> {
        let (_, pull, now) = self.held.as_mut()?;
        let (escape, at, down, shift) = ui.input(|input| {
            let pointer = &input.pointer;
            let escape = input.key_pressed(Key::Escape);
            (
                escape,
                pointer.interact_pos(),
                pointer.primary_down(),
                input.modifiers.shift,
            )
        });
        if escape {
            self.held = None;
            return None;
        }
        if let Some(at) = at {
            *now = pull.to(stage.pixel_of(at), shift);
        }
        if down {
            return None;
        }
        let (clip, _, now) = self.held.take()?;
        // Un clip animé prend l'image clé de l'instant, un clip fixe sa
        // nouvelle valeur (SV-422).
        let held = framed.block.transform.clone().unwrap_or_default();
        let posed = held.posed_at(framed.offset, now).ok()?;
        let edit = Edit::transform(framed.scene, &clip, posed)?;
        self.pending = Some((clip, now));
        Some(edit)
    }

    /// Le curseur de la poignée que le pointeur tient ou survole dans
    /// `room`.
    fn point(&self, ui: &Ui, (room, outline): (Rect, &Outline), open: bool) {
        let grab = match &self.held {
            Some((_, pull, _)) => Some((pull.grab, true)),
            None if open => ui
                .input(|input| input.pointer.hover_pos())
                .filter(|at| room.contains(*at))
                .and_then(|at| outline.grab(at))
                .map(|grab| (grab, false)),
            None => None,
        };
        if let Some((grab, held)) = grab {
            ui.ctx().set_cursor_icon(handles::cursor(grab, held));
        }
    }
}

/// La pose de `block` à `offset` ; l'image neutre si elle ne se calcule
/// pas, ce qu'aucun instant d'un clip posé ne fait.
pub(in crate::window) fn pose_at(block: &Block, offset: Timecode) -> Pose {
    let transform = block.transform.clone().unwrap_or_default();
    transform.at(offset).unwrap_or_default()
}
