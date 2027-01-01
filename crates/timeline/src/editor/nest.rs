//! Imbriquer et désimbriquer depuis l'éditeur (SV-525) : chacun un seul
//! pas d'historique, qui se défait en remettant la pile entière telle
//! qu'elle était — des clips quittent plusieurs pistes, leurs groupes de
//! liens avec eux, et aucun inverse exact ne se calcule simplement.
//!
//! Le contenu du bloc n'est pas dans la timeline : défaire une
//! imbrication rend les clips et retire le bloc, le contenu restant gardé
//! là où l'appelant l'a mis, sans clip qui le cite ; la refaire remet le
//! bloc, qui le cite de nouveau.

use crate::editor::Editor;
use crate::editor::command::{Applied, Command, restore_all};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::ClipId;
use crate::media_ref::MediaRef;
use crate::nest::Nest;
use crate::timeline::{Nesting, Timeline};

/// [`Timeline::nest`].
struct Nested<'a> {
    plan: &'a Nesting,
    media: &'a MediaRef,
}

impl Command for Nested<'_> {
    type Output = ClipId;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<ClipId>, Error> {
        restore_all(timeline, |timeline| timeline.nest(self.plan, self.media))
    }
}

/// [`Timeline::unnest`].
struct Unnested<'a> {
    block: ClipId,
    nest: &'a Nest,
}

impl Command for Unnested<'_> {
    type Output = Vec<ClipId>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Vec<ClipId>>, Error> {
        restore_all(timeline, |timeline| timeline.unnest(self.block, self.nest))
    }
}

impl Editor {
    /// [`Timeline::nest`] : le bloc de `plan`, qui cite `media`, à la place
    /// des clips choisis. Un pas.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::nest`].
    pub fn nest(&mut self, plan: &Nesting, media: &MediaRef) -> Result<ClipId, Error> {
        let command = Nested { plan, media };
        self.history
            .execute(&mut self.timeline, &command, EditKind::Nest)
    }

    /// [`Timeline::unnest`] : les clips que le bloc `block` montre de
    /// `nest`, rendus à leurs pistes. Un pas.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::unnest`].
    pub fn unnest(&mut self, block: ClipId, nest: &Nest) -> Result<Vec<ClipId>, Error> {
        let command = Unnested { block, nest };
        self.history
            .execute(&mut self.timeline, &command, EditKind::Unnest)
    }
}

#[cfg(test)]
mod tests;
