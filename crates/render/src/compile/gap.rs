//! Un trou de la piste devient une branche vidéo de noir : un segment
//! sans clip actif, la place d'un clip désactivé, ou tout ce qu'une
//! piste muette couvre.
//!
//! ```text
//! color=c=black:s=WxH:r=R:d=D[v2]
//! ```
//!
//! Une source sans entrée, déjà à la résolution et à la cadence de la
//! timeline : rien à ramener, `concat` la prend telle quelle. Sur une
//! piste supérieure (SV-401, `compose.rs`), ce noir est d'alpha nul,
//! `c=black@0` : le trou laisse voir la piste du dessous.

use crate::domain::Error;
use crate::graph::{FilterNode, VideoLabel};

use super::Builder;
use super::fade::Part;
use super::time::{rate, seconds};

impl Builder<'_> {
    /// Du noir pendant toute la pièce, poignées comprises.
    ///
    /// Un trou n'a pas de source où aller chercher le matériau qu'un
    /// fondu voisin lui prend : il en fabrique, et sa poignée est donc
    /// toujours disponible — c'est pourquoi `transitions.rs` ne lui
    /// demande rien.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si la durée ne s'écrit pas en
    /// microsecondes.
    pub(super) fn gap(&mut self, part: Part) -> Result<VideoLabel, Error> {
        let (width, height) = self.settings.resolution();
        let out = self.labels.video();
        self.graph.nodes.push(FilterNode::new(
            "color",
            [
                ("c", self.ground.black().to_owned()),
                ("s", format!("{width}x{height}")),
                ("r", rate(self.settings.frame_rate())),
                ("d", seconds(part.duration()?)?),
            ],
            [],
            [out.into()],
        ));
        Ok(out)
    }
}
