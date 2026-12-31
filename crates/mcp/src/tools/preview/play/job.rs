//! Le rendu d'un fichier de la lecture (SV-366) : H.264 à CRF 28 et AAC
//! 128 kbit/s, à l'allure d'un brouillon (`take.rs`). Une lecture fait
//! entendre les pistes guide, qu'aucun export ne porte (SV-485).

use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;

use svarog_media::MediaIndex;
use svarog_render::{
    AudioCodec, Container, Crf, Encoding, Mixdown, OutputPreset, Pace, RateControl, RenderJob,
    RenderOutput, Streams, Subtitles, VideoCodec,
};
use svarog_timeline::{TimeRange, Timeline};

use crate::error::ToolError;

/// Le facteur de qualité d'une lecture : dix crans au-dessus de celui d'un
/// envoi, assez pour un moniteur réduit.
const CRF_28: Crf = match Crf::new(28) {
    Ok(crf) => crf,
    // Évalué à la compilation : un facteur hors bornes ici refuse le build.
    Err(_) => unreachable!(),
};

/// Le débit du son : ce qu'une écoute de contrôle demande.
const AAC_128: NonZeroU32 = match NonZeroU32::new(128) {
    Some(kbps) => kbps,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Le rendu de `streams` de `timeline` sur `range` ou en entier, vers
/// `part`, en H.264 et AAC légers, les répliques `subtitles` incrustées
/// s'il y en a (SV-479).
pub(super) fn job_of(
    timeline: &Arc<Timeline>,
    media: &Arc<MediaIndex>,
    (streams, part): (Streams, &Path),
    (range, subtitles): (Option<TimeRange>, Option<Subtitles>),
) -> Result<RenderJob, ToolError> {
    let encoding = Encoding::new(
        VideoCodec::H264(RateControl::Crf(CRF_28)),
        AudioCodec::Aac { kbps: AAC_128 },
        Container::Mp4,
    )?;
    let output = RenderOutput {
        path: part.to_path_buf(),
        preset: OutputPreset::Custom(encoding),
        prefer_hardware: false,
        subtitles,
        fit: svarog_render::Fit::Exact,
    };
    let job = RenderJob::new(Arc::clone(timeline), Arc::clone(media), output, range)?;
    let heard = Mixdown {
        audition: true,
        ..Mixdown::default()
    };
    Ok(job
        .with_streams(streams)
        .with_pace(Pace::Draft)
        .with_mixdown(heard))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tue : une lecture rendue comme un export, qui tairait le guide
    /// (SV-485).
    #[test]
    fn a_playback_render_lets_the_guide_tracks_be_heard() -> Result<(), Box<dyn std::error::Error>>
    {
        let timeline = Arc::new(svarog_timeline::fixtures::simple_cut()?);
        let media = Arc::new(MediaIndex::default());
        let part = Path::new("son.part.mp4");
        let job = job_of(&timeline, &media, (Streams::Sound, part), (None, None))?;
        assert!(job.mixdown.audition);
        Ok(())
    }
}
