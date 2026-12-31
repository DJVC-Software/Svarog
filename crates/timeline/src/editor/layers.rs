//! Les calques texte de l'éditeur : poser, modifier, retirer.
//!
//! Les trois se défont en remettant la piste touchée telle qu'elle était,
//! O(k) pour ses k clips, transitions et calques. L'inverse exact de poser
//! serait de retirer par identifiant, mais il ne serait pas exact :
//! [`Track::add_layer`](crate::Track::add_layer) ne refuse pas un
//! identifiant déjà porté, et un retrait par identifiant emporterait alors
//! le premier des jumeaux, pas forcément celui qu'on vient de poser. La
//! piste remise ne se trompe pas de calque. Modifier et retirer cherchent
//! d'abord la piste qui porte le calque ([`Timeline::layer`]) : c'est
//! elle seule que l'instantané garde.

use crate::editor::Editor;
use crate::editor::command::{Applied, Command, restore_track};
use crate::editor::kind::EditKind;
use crate::error::{Error, LayerError};
use crate::ids::{LayerId, TrackId};
use crate::text_layer::TextLayer;
use crate::timeline::Timeline;

/// [`Timeline::add_layer`] sur la piste `track`.
struct AddLayer {
    track: TrackId,
    layer: TextLayer,
}

impl Command for AddLayer {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        restore_track(timeline, self.track, |timeline| {
            timeline.add_layer(self.track, self.layer.clone())
        })
    }
}

/// [`Timeline::replace_layer`] sur la piste qui porte le calque.
struct UpdateLayer {
    layer: TextLayer,
}

impl Command for UpdateLayer {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let id = self.layer.id;
        let (track, current) = timeline
            .layer(id)
            .ok_or(LayerError::UnknownLayer { layer: id })?;
        if *current == self.layer {
            // Rien ne change : rien n'est écrit, et un pas qui ne défait
            // rien ne se garde pas.
            return Ok(((), None));
        }
        let track = track.id();
        restore_track(timeline, track, |timeline| {
            timeline.replace_layer(self.layer.clone())
        })
    }
}

/// [`Track::remove_layer`](crate::Track::remove_layer) sur la piste qui
/// porte le calque.
struct RemoveLayer {
    id: LayerId,
}

impl Command for RemoveLayer {
    type Output = Option<TextLayer>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Option<TextLayer>>, Error> {
        let Some(track) = timeline.layer(self.id).map(|(track, _)| track.id()) else {
            return Ok((None, None));
        };
        restore_track(timeline, track, |timeline| {
            Ok(timeline
                .track_mut(track)
                .and_then(|track| track.remove_layer(self.id)))
        })
    }
}

impl Editor {
    /// [`Timeline::add_layer`] sur la piste `track` ; se défait en
    /// remettant la piste telle qu'elle était.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::add_layer`].
    pub fn add_layer(&mut self, track: TrackId, layer: TextLayer) -> Result<(), Error> {
        let command = AddLayer { track, layer };
        self.history
            .execute(&mut self.timeline, &command, EditKind::AddLayer)
    }

    /// [`Timeline::replace_layer`] sur la piste qui porte le calque de même
    /// identifiant que `layer` : `layer` prend sa place, sa plage comprise.
    /// Se défait en remettant la piste telle qu'elle était ; remplacer un
    /// calque par lui-même n'écrit rien et ne se garde pas.
    ///
    /// # Errors
    ///
    /// [`LayerError::UnknownLayer`] si aucun calque ne porte l'identifiant
    /// de `layer` ; puis celles de [`Timeline::replace_layer`], dont la
    /// trame d'une plage déplacée. Rien n'est écrit sur refus, ni dans la
    /// timeline ni dans l'historique.
    pub fn update_layer(&mut self, layer: TextLayer) -> Result<(), Error> {
        let command = UpdateLayer { layer };
        self.history
            .execute(&mut self.timeline, &command, EditKind::UpdateLayer)
    }

    /// Retire le calque `id` de la piste qui le porte et le rend ; `None`,
    /// et rien à défaire, si aucun calque ne le porte. Se défait en
    /// remettant la piste telle qu'elle était.
    pub fn remove_layer(&mut self, id: LayerId) -> Option<TextLayer> {
        // `RemoveLayer` ne refuse rien : un calque absent rend `None` sans
        // rien écrire.
        self.history
            .execute(
                &mut self.timeline,
                &RemoveLayer { id },
                EditKind::RemoveLayer,
            )
            .unwrap_or(None)
    }
}

#[cfg(test)]
mod tests;
