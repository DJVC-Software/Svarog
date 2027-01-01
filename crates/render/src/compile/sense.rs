//! Le sens et l'arrêt d'un clip (SV-428).
//!
//! ```text
//! [v2]setpts=expr=PTS-STARTPTS[v3];[v3]reverse[v4]
//! [a2]asetpts=expr=PTS-STARTPTS[a3];[a3]areverse[a4]
//! [N:v:0]trim=start=S:end=E[v2];[v2]setpts=expr=PTS-STARTPTS[v3];
//! [v3]trim=end_frame=1[v4]
//! ```
//!
//! **À l'envers**, la piste lit la source depuis sa fin : la pièce qui
//! commence `d` après le clip lit, à l'endroit, `[S + d·v, …)` ; à
//! l'envers, la même longueur finissant à `E − d·v`. Les bornes de
//! `clip.rs` se calculent à l'endroit puis se **reflètent** autour du
//! milieu de la source — poignées comprises, qui tombent alors de l'autre
//! côté de la source, celui que la piste lit au bord du fondu. `reverse`
//! et `areverse` retournent ce qui a été taillé, avant la vitesse : ils
//! gardent en mémoire toute la pièce, ce qui borne la longueur d'un clip
//! inversé à ce que la machine tient.
//!
//! **Figé**, le clip tient la première trame de sa source : un seul
//! `trim` de trame après la remise à zéro, et l'épinglage de `pin.rs`
//! clone cette trame sur toute la pièce. Aucune vitesse ne s'applique,
//! si bien que la vitesse minuscule qui donne sa durée à une image figée
//! d'une trame n'est pas jugée contre les bornes de `speed.rs`. Son son
//! est du silence.

use svarog_timeline::{Clip, Timecode};

use crate::domain::Error;
use crate::graph::{AudioLabel, InputIndex, VideoLabel};

use super::fade::Part;
use super::time::seconds;
use super::{Builder, overflow};

/// Aucune option : `reverse` et `areverse` n'en prennent pas.
const NONE: [(&str, &str); 0] = [];

/// `bounds`, calculées à l'endroit, reflétées autour du milieu de la
/// source de `clip` s'il joue à l'envers.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si une borne reflétée sort de l'étendue de
/// [`Timecode`].
pub(super) fn sensed(
    clip: &Clip,
    (start, end): (Timecode, Timecode),
) -> Result<(Timecode, Timecode), Error> {
    if !clip.reverse {
        return Ok((start, end));
    }
    let sum = clip
        .source
        .start()
        .checked_add(clip.source.end())
        .map_err(overflow)?;
    let mirrored = |bound: Timecode| sum.checked_sub(bound).map_err(overflow);
    Ok((mirrored(end)?, mirrored(start)?))
}

impl Builder<'_> {
    /// `[label]` retourné si `clip` joue à l'envers ; tel quel sinon.
    pub(super) fn turned(&mut self, clip: &Clip, label: VideoLabel) -> VideoLabel {
        if clip.reverse {
            return self.video_node("reverse", NONE, label);
        }
        label
    }

    /// Le son `[label]` retourné si `clip` joue à l'envers.
    pub(super) fn turned_audio(&mut self, clip: &Clip, label: AudioLabel) -> AudioLabel {
        if clip.reverse {
            return self.audio_node("areverse", NONE, label);
        }
        label
    }

    /// La branche de `clip` figé sur `part` : la première trame de sa
    /// source, tenue toute la pièce.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si un instant de la source ou de la pièce
    /// déborde.
    pub(super) fn frozen(
        &mut self,
        clip: &Clip,
        part: Part,
        source: InputIndex,
    ) -> Result<VideoLabel, Error> {
        let bounds = (clip.source.start(), clip.source.end());
        let start = self.captured(clip, bounds)?;
        let steadied = self.steadied(clip, source.video(0));
        let trimmed = self.video_node(
            "trim",
            [("start", seconds(start)?), ("end", seconds(bounds.1)?)],
            steadied,
        );
        let reset = self.video_node("setpts", [("expr", "PTS-STARTPTS")], trimmed);
        let single = self.video_node("trim", [("end_frame", "1")], reset);
        let head = part.head.unwrap_or(Timecode::ZERO);
        let origin = part
            .range
            .start()
            .checked_sub(clip.position)
            .and_then(|offset| offset.checked_sub(head))
            .map_err(overflow)?;
        self.framed_branch(single, clip, (part, origin))
    }
}
