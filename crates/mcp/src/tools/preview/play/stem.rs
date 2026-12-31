//! La tige d'une lecture (SV-469, `live.rs`) : le son des seuls clips que
//! la fenêtre ne mixe pas en direct, rendu à part par la file et nommé par
//! l'empreinte de son son, sous `playback/stem/`. Toucher un clip mixé en
//! direct ne la change pas : il n'y est pas.

use std::path::Path;
use std::sync::Arc;

use svarog_media::MediaIndex;
use svarog_render::{RenderJob, Streams};
use svarog_timeline::{ClipId, Timeline};

use crate::error::{ToolError, ToolFailure};

use super::live::Reason;
use super::print::{Montage, Side, fingerprint};
use super::prune::WHOLE;
use super::take::{Piece, Take, broken, job_of};

/// Le son des clips que la fenêtre ne mixe pas en direct (SV-469,
/// `live.rs`) : son fichier, ces clips, et la timeline qui ne garde
/// qu'eux.
pub(super) struct Stem {
    /// Le fichier de la tige.
    pub(super) piece: Piece,
    /// Les clips qu'elle porte, et pourquoi.
    pub(super) clips: Vec<(ClipId, Reason)>,
    /// La timeline qui ne garde qu'eux.
    timeline: Arc<Timeline>,
}

impl Take {
    /// Le rendu du son de `stem`, la tige de ce montage.
    ///
    /// # Errors
    ///
    /// Ceux de [`Take::job`].
    pub(super) fn stem_job(&self, stem: &Stem) -> Result<RenderJob, ToolError> {
        let part = (Streams::Sound, stem.piece.part.as_path());
        job_of(&stem.timeline, &self.media, part, (None, None))
    }
}

/// La tige de `timeline`, qui porte `clips`, nommée par l'empreinte de
/// son son sous le répertoire de lecture.
pub(super) fn stemmed(
    timeline: Timeline,
    clips: Vec<(ClipId, Reason)>,
    (media, dir): (&MediaIndex, &Path),
) -> Result<Stem, ToolFailure> {
    let written = serde_json::to_value(&timeline).map_err(|error| broken(&error))?;
    let montage = Montage {
        written: &written,
        duration: timeline.duration(),
        media,
    };
    let key = fingerprint(&montage, Side::Sound).map_err(|error| broken(&error))?;
    Ok(Stem {
        piece: Piece::named(&dir.join("stem"), &key, WHOLE),
        clips,
        timeline: Arc::new(timeline),
    })
}
