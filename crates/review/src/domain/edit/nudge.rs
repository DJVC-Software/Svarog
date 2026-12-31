//! Décaler la sélection d'une trame (SV-466), Alt+Gauche ou Alt+Droite,
//! comme le « nudge » de Premiere et de Resolve : chaque clip choisi
//! bouge d'autant sur sa piste, ses membres liés avec lui.
//!
//! **Un lot de `move`**, comme le glissé d'une sélection (`grip/flock.rs`) :
//! un seul Ctrl+Z le défait, et le serveur le juge tout ou rien ; un
//! voisin qui bloque le refuse sans rien écrire. Du plus avancé dans le
//! sens du décalage au moins avancé, pour qu'aucun ne heurte la place
//! qu'un autre n'a pas encore quittée.
//!
//! **Un clip déjà emporté ne bouge pas deux fois** : un membre lié d'un
//! clip choisi, choisi lui aussi, suit son groupe.

use svarog_timeline::Timecode;

use super::{Edit, Op, Party};
use crate::domain::scene::{ItemId, Scene};

impl Edit {
    /// Les clips `clips` décalés de `frames` trames à la cadence de
    /// `scene` ; `None` sans clip qui se prenne (`party.rs`), si l'un est
    /// sur une piste verrouillée, ou si l'un passerait avant le début.
    #[must_use]
    pub fn nudge(scene: &Scene, clips: &[ItemId], frames: i64) -> Option<Self> {
        let delta = Timecode::from_frames(frames, scene.frame_rate()).ok()?;
        let mut parties: Vec<Party> = Vec::new();
        for clip in clips {
            let carried = parties
                .iter()
                .any(|party| party.all().any(|placed| placed.clip == *clip));
            if !carried {
                parties.push(Party::take(scene, clip)?);
            }
        }
        if parties.is_empty() {
            return None;
        }
        parties.sort_by(|a, b| {
            let (a, b) = (a.piece.span.start(), b.piece.span.start());
            if frames > 0 { b.cmp(&a) } else { a.cmp(&b) }
        });
        let mut ops = Vec::new();
        let mut guard = Vec::new();
        for party in &parties {
            let at = party.piece.span.start().checked_add(delta).ok()?;
            if at < Timecode::ZERO {
                return None;
            }
            ops.push(Op::Move {
                clip: party.piece.clip.clone(),
                track: party.piece.track.clone(),
                at,
            });
            guard.extend(party.guard());
        }
        Some(Self::together(ops, guard))
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::Timecode;

    use crate::domain::edit::{Edit, Op};
    use crate::domain::scene::ItemId;
    use crate::domain::scene::tests::test_scene;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Le projet de test : plan1 (clip 6) en [0, 3), à 24 i/s.
    #[test]
    fn a_clip_at_the_start_cannot_move_before_it() -> TestResult {
        let scene = test_scene()?;
        assert_eq!(Edit::nudge(&scene, &[ItemId("6".to_owned())], -1), None);
        Ok(())
    }

    #[test]
    fn a_nudge_moves_the_clip_one_frame_on_its_track() -> TestResult {
        let scene = test_scene()?;
        let edit = Edit::nudge(&scene, &[ItemId("6".to_owned())], 1).ok_or("rien")?;
        let Op::Move { at, .. } = edit.op else {
            return Err("pas un move".into());
        };
        assert_eq!(at, Timecode::new(1, 24)?);
        Ok(())
    }
}
