//! L'image d'un clip dans l'éditeur : sa transformation (SV-396), sa
//! couleur (SV-397), ses mouvements (SV-431) et ses effets (SV-446).
//!
//! Chacune s'écrit entière, en un pas : l'inspecteur règle neuf valeurs
//! de transformation et cinq de couleur, et un pas par valeur pour un
//! seul glissé de la position (deux valeurs) ou un « Réinitialiser »
//! ferait défaire à moitié. L'inverse remet celle d'avant ; la même ne
//! s'écrit pas et ne se garde pas.

use crate::clip::{ColorGrade, Look, Motion, Transform, VideoEffects};
use crate::editor::Editor;
use crate::editor::command::{Applied, Command, Inverse};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::ClipId;
use crate::timeline::Timeline;

/// [`Timeline::set_look`].
pub(super) struct SetLook {
    pub(super) clip: ClipId,
    pub(super) look: Look,
}

impl Command for SetLook {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let before = timeline.set_look(self.clip, self.look.clone())?;
        let inverse = (before != self.look).then(|| {
            let inverse: Inverse = Box::new(Self {
                clip: self.clip,
                look: before,
            });
            inverse
        });
        Ok(((), inverse))
    }
}

impl Editor {
    /// Donne au clip `clip` la transformation `transform` entière : place,
    /// taille, rotation, opacité et recadrage de son image. Se défait en
    /// lui rendant celle d'avant. Seul le clip nommé change.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée.
    /// Rien n'est écrit sur refus.
    pub fn set_transform(&mut self, clip: ClipId, transform: Transform) -> Result<(), Error> {
        let command = SetLook {
            clip,
            look: Look::Transform(transform),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetTransform)
    }

    /// Donne au clip `clip` la correction de couleur `color` entière :
    /// luminosité, contraste, saturation, gamma et température. Se défait
    /// en lui rendant celle d'avant. Seul le clip nommé change.
    ///
    /// # Errors
    ///
    /// Comme [`Editor::set_transform`].
    pub fn set_color(&mut self, clip: ClipId, color: ColorGrade) -> Result<(), Error> {
        let command = SetLook {
            clip,
            look: Look::Color(color),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetColor)
    }

    /// Donne au clip `clip` les mouvements de caméra `motion` entiers :
    /// punchs, tremblements et pulsation (SV-431). Se défait en lui
    /// rendant ceux d'avant. Seul le clip nommé change.
    ///
    /// # Errors
    ///
    /// Comme [`Editor::set_transform`].
    pub fn set_motion(&mut self, clip: ClipId, motion: Motion) -> Result<(), Error> {
        let command = SetLook {
            clip,
            look: Look::Motion(motion),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetMotion)
    }

    /// Donne au clip `clip` les effets d'image `effects` entiers : flou,
    /// netteté, vignette, grain, noir et blanc et LUT (SV-446). Se défait
    /// en lui rendant ceux d'avant. Seul le clip nommé change.
    ///
    /// # Errors
    ///
    /// Comme [`Editor::set_transform`].
    pub fn set_video_effects(&mut self, clip: ClipId, effects: VideoEffects) -> Result<(), Error> {
        let command = SetLook {
            clip,
            look: Look::VideoEffects(effects),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetVideoEffects)
    }

    /// Lit le clip `clip` à l'envers, ou le remet à l'endroit (SV-428) :
    /// sa place et sa source restent, le début de la piste joue la fin de
    /// la source. Se défait en lui rendant le sens d'avant. Seul le clip
    /// nommé change.
    ///
    /// # Errors
    ///
    /// Comme [`Editor::set_transform`].
    pub fn set_reverse(&mut self, clip: ClipId, reverse: bool) -> Result<(), Error> {
        let command = SetLook {
            clip,
            look: Look::Reverse(reverse),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetReverse)
    }
}

#[cfg(test)]
mod tests {
    use crate::animated::Animated;
    use crate::clip::{Clip, ColorGrade};
    use crate::editor::tests::{editor, placed, seconds, shape};
    use crate::level::Level;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Les clips de la timeline, dans l'ordre des pistes puis du temps.
    fn clips(editor: &Editor) -> Vec<Clip> {
        let tracks = editor.timeline().tracks();
        tracks
            .iter()
            .flat_map(|track| track.clips().values().cloned())
            .collect()
    }

    /// Une image réduite de moitié, poussée à droite, à moitié opaque.
    fn corner() -> Result<Transform, Box<dyn std::error::Error>> {
        Ok(Transform {
            x: Animated::Fixed(Level::new(480)?),
            scale: Animated::Fixed(Level::new(50)?),
            opacity: Animated::Fixed(Level::new(50)?),
            ..Transform::IDENTITY
        })
    }

    #[test]
    fn set_transform_is_one_step_undone_to_the_one_before() -> TestResult {
        let mut editor = editor()?;
        let (_, clip) = placed(&mut editor, 0, 2)?;
        let rank = editor.history_position();
        editor.set_transform(clip.id, corner()?)?;
        editor.set_transform(clip.id, corner()?)?;
        assert_eq!(editor.history_position(), rank + 1, "la même : rien");
        let transforms = |editor: &Editor| {
            clips(editor)
                .iter()
                .map(|c| c.transform.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(transforms(&editor), vec![corner()?]);
        assert_eq!(editor.undo()?, EditKind::SetTransform);
        assert_eq!(transforms(&editor), vec![Transform::IDENTITY]);
        editor.redo()?;
        assert_eq!(transforms(&editor), vec![corner()?]);
        Ok(())
    }

    #[test]
    fn set_color_is_one_step_and_leaves_the_transform_alone() -> TestResult {
        let mut editor = editor()?;
        let (_, clip) = placed(&mut editor, 0, 2)?;
        editor.set_transform(clip.id, corner()?)?;
        let grey = ColorGrade {
            saturation: Level::new(0)?,
            ..ColorGrade::NEUTRAL
        };
        editor.set_color(clip.id, grey)?;
        let looks = |editor: &Editor| {
            let placed = clips(editor);
            placed
                .iter()
                .map(|c| (c.transform.clone(), c.color))
                .collect::<Vec<_>>()
        };
        assert_eq!(looks(&editor), vec![(corner()?, grey)]);
        assert_eq!(editor.undo()?, EditKind::SetColor);
        assert_eq!(looks(&editor), vec![(corner()?, ColorGrade::NEUTRAL)]);
        editor.redo()?;
        assert_eq!(looks(&editor), vec![(corner()?, grey)]);
        Ok(())
    }

    #[test]
    fn set_motion_is_one_step_undone_to_the_one_before() -> TestResult {
        let mut editor = editor()?;
        let (_, clip) = placed(&mut editor, 0, 2)?;
        let punched = Motion {
            punch: vec![crate::Punch {
                at: seconds(1)?,
                strength: Level::new(14)?,
            }],
            ..Motion::STILL
        };
        editor.set_motion(clip.id, punched.clone())?;
        let motions = |editor: &Editor| {
            let placed = clips(editor);
            placed.iter().map(|c| c.motion.clone()).collect::<Vec<_>>()
        };
        assert_eq!(motions(&editor), vec![punched]);
        assert_eq!(editor.undo()?, EditKind::SetMotion);
        assert_eq!(motions(&editor), vec![Motion::STILL]);
        Ok(())
    }

    #[test]
    fn set_video_effects_is_one_step_undone_to_the_ones_before() -> TestResult {
        let mut editor = editor()?;
        let (_, clip) = placed(&mut editor, 0, 2)?;
        let blurred = VideoEffects {
            blur: Animated::Fixed(Level::new(40)?),
            ..VideoEffects::NEUTRAL
        };
        editor.set_video_effects(clip.id, blurred.clone())?;
        let looks = |editor: &Editor| {
            let placed = clips(editor);
            placed
                .iter()
                .map(|c| c.video_effects.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(looks(&editor), vec![blurred]);
        assert_eq!(editor.undo()?, EditKind::SetVideoEffects);
        assert_eq!(looks(&editor), vec![VideoEffects::NEUTRAL]);
        Ok(())
    }

    #[test]
    fn set_reverse_is_one_step_undone_to_the_sense_before() -> TestResult {
        let mut editor = editor()?;
        let (_, clip) = placed(&mut editor, 0, 2)?;
        editor.set_reverse(clip.id, true)?;
        let senses = |editor: &Editor| clips(editor).iter().map(|c| c.reverse).collect::<Vec<_>>();
        assert_eq!(senses(&editor), vec![true]);
        assert_eq!(editor.undo()?, EditKind::SetReverse);
        assert_eq!(senses(&editor), vec![false]);
        Ok(())
    }

    #[test]
    fn a_locked_track_refuses_a_transform_and_keeps_nothing() -> TestResult {
        let mut editor = editor()?;
        let (track, clip) = placed(&mut editor, 0, 2)?;
        editor.set_locked(track, true)?;
        let before = shape(editor.timeline());
        let rank = editor.history_position();
        let refused = editor.set_transform(clip.id, corner()?);
        assert!(
            matches!(refused, Err(Error::TrackLocked { .. })),
            "{refused:?}"
        );
        assert_eq!(shape(editor.timeline()), before);
        assert_eq!(editor.history_position(), rank);
        Ok(())
    }

    #[test]
    fn both_halves_of_a_split_keep_the_transform() -> TestResult {
        let mut editor = editor()?;
        let (track, clip) = placed(&mut editor, 0, 2)?;
        editor.set_transform(clip.id, corner()?)?;
        editor.split(track, seconds(1)?)?;
        let halves: Vec<Transform> = clips(&editor).iter().map(|c| c.transform.clone()).collect();
        assert_eq!(halves, vec![corner()?, corner()?]);
        Ok(())
    }
}
