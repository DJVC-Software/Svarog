//! Ajustement de la durée d'une synthèse par un processus `ffmpeg`
//! (docs/INGENIERIE.md § 2.5, premier temps), selon la [`FitPolicy`] de
//! `fit.rs` : le rapport des durées et la décision dans `plan.rs`, la
//! ligne de commande dans `command.rs`, le processus ffmpeg dans
//! `produce.rs`, la sonde et l'assemblage ici.
//!
//! Trois processus par ajustement, tous par `platform::process` — tableau
//! d'arguments, délai, ligne de commande journalisée et rejouable. D'abord
//! `ffprobe` sur la synthèse : la durée qui compte est celle du fichier,
//! pas celle que [`SynthOutput::duration`] déclare — un MP3 comptait ses
//! trames avec le retard d'encodeur, la conversion en WAV (SV-061) l'a
//! retranché — et la sonde vaut pour tout format, WAV, FLAC ou MP3, là où
//! lire l'en-tête WAV en Rust n'aurait couvert que le premier et ajouté un
//! analyseur à tenir. Puis `ffmpeg -af <filtre>,apad -t <segment>` écrit
//! un WAV à côté, suffixé `-fit` (`command.rs`) : le filtre accélère, ou
//! rien, `apad` ajoute du silence sans fin et `-t` coupe à la durée du
//! segment, à l'échantillon près. Enfin `ffprobe` sur le fichier écrit :
//! [`FitOutput::Fitted`] rend ce qui est sur le disque, durée et forme,
//! pas ce qu'on a demandé — `-c:a pcm_s16le` a pu changer la forme de la
//! synthèse, et l'appelant ne l'apprendrait que par convention.
//!
//! Le port est synchrone et `platform::process` ne l'est pas : `ffmpeg`
//! est lancé par `media::launch::produce`, comme les extraits et les
//! vignettes de `media`, et l'échec traduit ici (`produce.rs`). Un `ffmpeg`
//! qui échoue ou dépasse le délai ne laisse pas de `-fit.wav` partiel
//! derrière lui.

use std::num::{NonZeroU8, NonZeroU32};
use std::path::Path;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaInfo, Prober, Stream};
use svarog_platform::process::Command;
use svarog_timeline::{Ratio, TimeRange};

use crate::error::Error;
use crate::fit::{FitOutput, FitPolicy};
use crate::synth::SynthOutput;
use crate::synth_request::{AudioFormat, AudioSpec};

use self::plan::Plan;
use self::produce::produce;

mod command;
mod plan;
mod produce;

/// Le filtre qui n'est pas dans toutes les constructions de ffmpeg.
const RUBBERBAND: &str = "rubberband";

/// Ajuste une synthèse à son segment, trois processus par ajustement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegFitter {
    binaries: FfmpegBinaries,
    timeout: Duration,
}

impl FfmpegFitter {
    /// `binaries` : ceux que [`FfmpegBinaries::discover`] a vérifiés — le
    /// chemin de `ffmpeg`, celui de `ffprobe`, et si `rubberband` est là ;
    /// `timeout` : au-delà, chaque processus est tué et l'ajustement rend
    /// [`Error::AudioUnreadable`] ou [`Error::FitFailed`].
    #[must_use]
    pub fn new(binaries: FfmpegBinaries, timeout: Duration) -> Self {
        Self { binaries, timeout }
    }

    /// Fait tenir `synth` dans `target` selon `policy`, et rend le WAV
    /// écrit à côté de `synth.path`, ou [`FitOutput::Overflow`] quand la
    /// synthèse déborde de plus que `policy` n'admet.
    ///
    /// Bloque le fil appelant le temps des processus, au plus trois fois
    /// `timeout`. Depuis une tâche tokio, passer par `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// [`Error::AudioUnreadable`] si la synthèse ne se sonde pas, ou si le
    /// fichier écrit ne se sonde pas ou n'a pas de flux audio ;
    /// [`Error::RatioOutOfBounds`] si les durées ne se comparent pas à la
    /// milliseconde ; [`Error::FitFailed`] si ffmpeg ne se lance pas,
    /// dépasse le délai ou termine en échec, avec ses derniers octets de
    /// stderr.
    pub fn fit(
        &self,
        synth: &SynthOutput,
        target: TimeRange,
        policy: &FitPolicy,
    ) -> Result<FitOutput, Error> {
        let measured = self.probe(&synth.path)?.duration;
        let ratio = plan::ratio_of(measured, target.duration())?;
        let has_rubberband = self.binaries.has_filter(RUBBERBAND);
        let Plan::Fit { stretch } = plan::decide(policy, ratio, has_rubberband) else {
            tracing::info!(path = %synth.path.display(), ?ratio, "synthèse trop longue");
            return Ok(FitOutput::Overflow { ratio });
        };
        let stretched_by = stretch.map_or_else(Ratio::default, |_| ratio);
        let filters = command::filter_chain(stretch, stretched_by);
        let output = command::output_path(&synth.path);
        let command = Command::new(
            self.binaries.ffmpeg(),
            command::arguments(&synth.path, &filters, target.duration(), &output),
            self.timeout,
        );
        produce(&command, &synth.path, &output)?;
        let written = self.probe(&output)?;
        let spec = audio_spec(&output, &written)?;
        tracing::info!(
            path = %output.display(),
            duration = %written.duration,
            ?stretched_by,
            "synthèse ajustée"
        );
        Ok(FitOutput::Fitted {
            path: output,
            spec,
            duration: written.duration,
            stretched_by,
        })
    }

    fn probe(&self, path: &Path) -> Result<MediaInfo, Error> {
        let prober = FfprobeProber::new(self.binaries.ffprobe().to_path_buf(), self.timeout);
        prober.probe(path).map_err(|error| Error::AudioUnreadable {
            path: path.to_path_buf(),
            detail: error.to_string(),
        })
    }
}

/// La forme du fichier écrit, lue sur son premier flux audio ; le
/// conteneur est celui que `command.rs` demande, un WAV.
fn audio_spec(path: &Path, info: &MediaInfo) -> Result<AudioSpec, Error> {
    let unreadable = |detail: &str| Error::AudioUnreadable {
        path: path.to_path_buf(),
        detail: detail.to_owned(),
    };
    let (sample_rate, channels) = info
        .streams
        .iter()
        .find_map(|stream| match stream {
            Stream::Audio {
                sample_rate,
                channels,
                ..
            } => Some((NonZeroU32::new(*sample_rate), NonZeroU8::new(*channels))),
            _ => None,
        })
        .ok_or_else(|| unreadable("aucun flux audio"))?;
    match (sample_rate, channels) {
        (Some(sample_rate), Some(channels)) => Ok(AudioSpec {
            sample_rate,
            channels,
            format: AudioFormat::Wav,
        }),
        _ => Err(unreadable("flux audio sans fréquence ou sans canal")),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{FrameRate, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn probed(streams: Vec<Stream>) -> Result<MediaInfo, Box<dyn StdError>> {
        Ok(MediaInfo::new(
            Path::new("s-fit.wav"),
            "wav".to_owned(),
            Timecode::new(2, 1)?,
            streams,
        )?)
    }

    #[test]
    fn the_spec_is_read_on_the_first_audio_stream_of_the_written_file() -> TestResult {
        let info = probed(vec![Stream::Audio {
            codec: "pcm_s16le".to_owned(),
            sample_rate: 44_100,
            channels: 2,
            layout: Some("stereo".to_owned()),
            language: None,
        }])?;
        assert_eq!(
            audio_spec(Path::new("s-fit.wav"), &info)?,
            AudioSpec {
                sample_rate: NonZeroU32::try_from(44_100)?,
                channels: NonZeroU8::try_from(2)?,
                format: AudioFormat::Wav,
            }
        );
        Ok(())
    }

    #[test]
    fn a_written_file_without_audio_stream_is_unreadable() -> TestResult {
        let info = probed(vec![Stream::Video {
            codec: "rawvideo".to_owned(),
            width: 16,
            height: 16,
            frame_rate: FrameRate::FPS_25,
            pixel_format: "rgba".to_owned(),
            color: None,
        }])?;
        match audio_spec(Path::new("s-fit.wav"), &info) {
            Err(Error::AudioUnreadable { path, detail }) => {
                assert_eq!(path, Path::new("s-fit.wav"));
                assert_eq!(detail, "aucun flux audio");
            }
            other => return Err(format!("attendu AudioUnreadable, obtenu {other:?}").into()),
        }
        Ok(())
    }
}
