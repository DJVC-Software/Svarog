//! Ce qu'est une tâche de rendu : la timeline à rendre, l'index qui dit où
//! sont ses médias, la sortie à écrire et, s'il y en a un, l'intervalle à
//! rendre plutôt que le tout. Entités du crate (docs/INGENIERIE.md § 2.1) :
//! la tâche ici, sa sortie dans `output.rs`, l'encodage de celle-ci dans
//! `encoding.rs` et `crf.rs`, ce que chaque preset vaut en arguments
//! ffmpeg dans `presets.rs`, sa progression dans `progress.rs` et
//! `percent.rs`, son identifiant et son issue dans `outcome.rs`, où en
//! est un rendu que la file suit dans `status.rs`, ses sous-titres dans
//! `subtitles.rs` — que `srt.rs` lit et qu'`ass.rs` réécrit pour
//! libass —, ses erreurs dans `error.rs`, les deux énumérations qu'elles
//! nomment autour de ffmpeg dans `outputs.rs` et ce que le compilateur
//! refuse encore dans `unsupported.rs`, le côté d'une coupe qu'un refus de
//! fondu nomme dans `handle.rs` ; le port (`port.rs`) ne fait que
//! les consommer.
//!
//! Le rendu est asynchrone : la tâche part dans l'adaptateur et l'éditeur
//! continue. Elle tient donc sa timeline et son index en `Arc`, jamais par
//! référence — un emprunt lierait l'éditeur à la durée du rendu — et jamais
//! par copie : une [`Timeline`] ne se clone pas, elle porte le générateur
//! d'identifiants, et l'`Arc` laisse la file (SV-080), le compilateur
//! (SV-071) et le calcul du pourcentage (SV-078) lire la même sans la
//! copier. C'est l'appelant qui fait l'instantané : la timeline relue de
//! son écriture, ou celle qu'il n'édite plus.

use std::sync::Arc;

use svarog_media::MediaIndex;
use svarog_timeline::{TimeRange, Timeline};

pub use self::ass::plan::{
    Beat, BeatLine, CaptionDress, CaptionPlan, CaptionShade, ENTRANCE_MS, Edge, POP_FROM, Spot,
};
pub use self::ass::{caption_plan, srt_to_ass, srt_to_ass_measured};
pub use self::crf::Crf;
pub use self::cube::{CubeDefect, check_cube};
pub use self::encoding::{AudioCodec, Container, Encoding, RateControl, VideoCodec};
pub use self::error::Error;
pub use self::face::FaceMetrics;
pub(crate) use self::face::{heavy, outline_cap};
pub use self::fit::Fit;
pub use self::handle::Handle;
pub use self::mixdown::{Mixdown, Stem};
pub use self::outcome::{RenderId, RenderResult};
pub use self::output::{OutputPreset, RenderOutput};
pub use self::outputs::{GraphOutput, RenderFile};
pub use self::pace::Pace;
pub use self::percent::Percent;
pub use self::progress::Progress;
pub use self::srt::{SrtDefect, srt_cues};
pub use self::status::{RenderEntry, RenderStatus};
pub use self::streams::Streams;
pub use self::subtitles::{AssStyle, SubtitleMode, Subtitles};
pub use self::unsupported::Unsupported;
// Le compilateur traduit par là les débordements que `timeline` lui rend,
// et rejoue par là la règle de l'intervalle à rendre : elle est écrite une
// fois, et la fonction `compile()` est publique.
pub(crate) use self::overflow::overflow;
pub(crate) use self::range::check_range;

mod ass;
mod crf;
mod cube;
mod encoding;
mod error;
mod face;
mod fit;
mod handle;
mod mixdown;
mod outcome;
mod output;
mod outputs;
mod overflow;
mod pace;
mod percent;
mod presets;
mod progress;
mod range;
mod srt;
mod status;
mod streams;
mod subtitles;
mod unsupported;

/// Une tâche de rendu.
///
/// [`RenderJob::new`] refuse ce que le moteur ne saurait lancer ; les
/// champs restent publics, comme ceux du domaine
/// ([`svarog_media::MediaInfo`]).
#[derive(Debug, Clone)]
pub struct RenderJob {
    /// Timeline à rendre, telle qu'elle est au lancement.
    pub timeline: Arc<Timeline>,
    /// Où sont les fichiers des médias que la timeline nomme.
    pub media_index: Arc<MediaIndex>,
    /// Où et comment écrire.
    pub output: RenderOutput,
    /// Intervalle à rendre ; `None` rend la timeline entière (SV-081 le
    /// fait honorer par le compilateur).
    pub range: Option<TimeRange>,
    /// Les flux à écrire ; [`RenderJob::new`] les écrit tous deux.
    pub streams: Streams,
    /// L'allure de l'encodeur logiciel ; celle d'un envoi par défaut.
    pub pace: Pace,
    /// Ce que le rendu tait, et ses pistes séparées (SV-484) ; rien par
    /// défaut.
    pub mixdown: Mixdown,
}

impl RenderJob {
    /// Tâche que le moteur sait lancer : une sortie nommée, et un
    /// intervalle, s'il y en a un, pris dans `[0, durée)` de la timeline
    /// et dont les deux bornes tombent sur une trame (`domain/range.rs`).
    ///
    /// # Errors
    ///
    /// [`Error::EmptyOutputPath`] si `output.path` est vide ;
    /// [`Error::FrameMismatch`] hors du cadre du preset, sans bandes (`fit.rs`) ;
    /// [`Error::RangeOutsideTimeline`] si `range` commence avant zéro ou
    /// finit après [`Timeline::duration`] — sur une timeline vide, tout
    /// intervalle est refusé ; [`Error::RangeOffFrame`] si son début ou
    /// sa fin ne tombe pas sur une frontière de trame.
    ///
    /// [`Error::PresentedMediaIndex`] si `media_index` présente un média
    /// ailleurs qu'où il a été importé : un rendu final lit les sources,
    /// et l'index d'aperçu de SV-287 nomme des proxys. C'est la seule
    /// porte par laquelle un proxy pourrait entrer dans un rendu livré,
    /// et elle est fermée ici plutôt qu'à l'adaptateur — les champs de
    /// la tâche sont publics comme ceux du domaine, et ce constructeur
    /// est ce que le crate garantit, exactement comme pour
    /// [`Error::EmptyOutputPath`].
    pub fn new(
        timeline: Arc<Timeline>,
        media_index: Arc<MediaIndex>,
        output: RenderOutput,
        range: Option<TimeRange>,
    ) -> Result<Self, Error> {
        if output.path.as_os_str().is_empty() {
            return Err(Error::EmptyOutputPath);
        }
        if media_index.is_presented() {
            return Err(Error::PresentedMediaIndex);
        }
        fit::check_frame(&output, timeline.settings().resolution())?;
        let duration = timeline.duration();
        let rate = timeline.settings().frame_rate();
        if let Some(range) = range {
            check_range(range, duration, rate)?;
        }
        Ok(Self {
            timeline,
            media_index,
            output,
            range,
            streams: Streams::Both,
            pace: Pace::Delivery,
            mixdown: Mixdown::default(),
        })
    }
}

#[cfg(test)]
mod tests;
