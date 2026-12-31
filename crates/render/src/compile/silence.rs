//! Le silence du graphe : une source sans entrée, à la forme de la
//! sortie audio.
//!
//! ```text
//! anullsrc=r=48000:cl=stereo:d=D[a1]
//! ```
//!
//! Deux emplois. Le premier est la sortie audio du graphe elle-même,
//! quand aucune piste ne sonne : le graphe a toujours deux sorties
//! ([`FilterGraph::outputs`](crate::FilterGraph::outputs)) et
//! l'adaptateur les encode toutes deux, si bien qu'une timeline sans son
//! rend une piste audio de silence plutôt qu'un fichier sans piste, que
//! certains lecteurs refusent. La durée est alors celle de la timeline,
//! pour que ffmpeg s'arrête de lui-même sans `-shortest`.
//!
//! Le second est une branche parmi d'autres (`audio.rs`) : le trou d'une
//! piste, la place d'un clip désactivé, ou un clip dont le média est
//! muet. La durée est celle du segment, et `concat` la met bout à bout
//! avec le son des clips voisins.
//!
//! 48 kHz stéréo, la forme que `audio.rs` donne à l'audio des clips
//! (`aresample`) : `concat` exige des entrées de même fréquence et de
//! même disposition de canaux, et les négocierait sinon vers celle du
//! premier clip venu — mesuré sur ffmpeg 9.0.1, un sinus mono en 44,1 kHz
//! enchaîné à ce silence rend du mono en 44,1 kHz.

use svarog_timeline::Timecode;

use crate::domain::Error;
use crate::graph::{AudioLabel, FilterNode};

use super::Builder;
use super::fade::Part;
use super::time::seconds;

impl Builder<'_> {
    /// Écrit la sortie audio du graphe : du silence pendant `duration`.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si la durée ne s'écrit pas en
    /// microsecondes.
    pub(super) fn silence(&mut self, duration: Timecode) -> Result<(), Error> {
        let out = self.graph.outputs.1;
        self.mute(duration, out)
    }

    /// Une branche de silence de toute la pièce, poignées comprises, sur
    /// une étiquette neuve.
    ///
    /// Comme le noir d'un trou (`gap.rs`), le silence fabrique le
    /// matériau qu'un fondu voisin lui prend.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si la durée ne s'écrit pas en
    /// microsecondes.
    pub(super) fn silent_branch(&mut self, part: Part) -> Result<AudioLabel, Error> {
        let out = self.labels.audio();
        self.mute(part.duration()?, out)?;
        Ok(out)
    }

    /// Écrit `out` : du silence pendant `duration`.
    fn mute(&mut self, duration: Timecode, out: AudioLabel) -> Result<(), Error> {
        self.graph.nodes.push(FilterNode::new(
            "anullsrc",
            [
                ("r", "48000".to_owned()),
                ("cl", "stereo".to_owned()),
                ("d", seconds(duration)?),
            ],
            [],
            [out.into()],
        ));
        Ok(())
    }
}
