//! Les encodeurs matériels du poste (docs/INGENIERIE.md § 4.3, levier 5),
//! sondés une fois au démarrage et substitués à l'encodeur logiciel quand
//! la sortie le demande, avec repli logiciel silencieux et journalisé.
//!
//! Le catalogue `-encoders` dit avec quoi ffmpeg a été compilé, pas ce que
//! le poste sait faire : `h264_nvenc` figure dans toute construction pour
//! Windows, avec ou sans carte NVIDIA, et `h264_amf` sans le pilote AMD
//! s'ouvre puis échoue. La seule preuve est un encodage : pour chaque
//! candidat d'[`HardwareEncoder::ALL`] présent au catalogue, une trame de
//! `testsrc` vers `-f null`, avec les réglages que la substitution lui
//! donnera (`encoder.rs`), sous un délai court (`probe.rs`). Un code de
//! sortie non nul, un délai dépassé, un lancement impossible : l'encodeur
//! est absent, et la détection ne rend jamais d'erreur. Ce qu'elle retient
//! et son repli se lisent en `info` ; chaque sonde en `debug`.
//!
//! Adaptateur, pas domaine (§ 2.1) : ce fichier lance des processus, sur
//! le `ffmpeg` que `media` a trouvé et vérifié. Ce qu'un encodeur retenu
//! change aux arguments d'une sortie se lit dans `args.rs`
//! ([`HardwareEncoders::args_for`]).

use std::time::Duration;

use svarog_media::FfmpegBinaries;

use crate::domain::VideoCodec;

pub use self::encoder::HardwareEncoder;

mod args;
mod encoder;
mod probe;

/// Une sonde encode une trame ; un encodeur qui prend plus de cinq
/// secondes pour cela — pilote qui attend un périphérique, session qui ne
/// s'ouvre pas — ne servira pas à rendre quatre fois plus vite que le
/// logiciel. Cinq candidats au plus : la détection tient sous la
/// demi-minute dans le pire cas.
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// Les encodeurs matériels que le poste sait lancer, dans l'ordre de
/// préférence d'[`HardwareEncoder::ALL`].
///
/// La valeur par défaut n'en a aucun : tout rendu est logiciel, ce que
/// veut un appelant qui ne sonde pas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HardwareEncoders {
    available: Vec<HardwareEncoder>,
}

impl HardwareEncoders {
    /// Sonde chaque candidat présent au catalogue `-encoders` de
    /// `binaries` et garde ceux qui encodent une trame.
    ///
    /// Jamais d'erreur : un échec de sonde est un encodeur absent. Une
    /// ligne `info` par encodeur retenu, ou une seule qui dit le repli
    /// logiciel quand la liste est vide.
    ///
    /// Bloquant : une sonde par candidat, jusqu'à cinq secondes chacune.
    /// Un appelant asynchrone l'appelle hors du fil de l'exécuteur
    /// (`tokio::task::spawn_blocking`), jamais directement sous tokio.
    #[must_use]
    pub fn detect(binaries: &FfmpegBinaries) -> Self {
        let available: Vec<HardwareEncoder> = HardwareEncoder::ALL
            .into_iter()
            .filter(|encoder| binaries.has_encoder(encoder.name()))
            .filter(|encoder| probe::encodes_one_frame(binaries.ffmpeg(), *encoder, PROBE_TIMEOUT))
            .collect();
        for encoder in &available {
            tracing::info!(encoder = encoder.name(), "encodeur matériel retenu");
        }
        if available.is_empty() {
            tracing::info!("aucun encodeur matériel : libx264");
        }
        Self { available }
    }

    /// Le premier encodeur retenu qui produit le codec de `video` ; `None`
    /// sans encodeur pour ce codec, et toujours pour `ProRes`, qu'aucun
    /// candidat ne produit.
    #[must_use]
    pub fn pick(&self, video: VideoCodec) -> Option<HardwareEncoder> {
        self.available
            .iter()
            .copied()
            .find(|encoder| encoder.produces(video))
    }

    /// Les noms des encodeurs retenus, dans leur ordre, à garder d'un
    /// lancement à l'autre (SV-417).
    #[must_use]
    pub fn names(&self) -> Vec<&'static str> {
        self.available
            .iter()
            .map(|encoder| encoder.name())
            .collect()
    }

    /// Les encodeurs que `names` nomment, gardés d'une sonde passée ; un
    /// nom qu'aucun candidat ne porte s'oublie.
    #[must_use]
    pub fn from_names(names: &[String]) -> Self {
        let available = names
            .iter()
            .filter_map(|name| {
                HardwareEncoder::ALL
                    .into_iter()
                    .find(|encoder| encoder.name() == name)
            })
            .collect();
        Self { available }
    }

    /// Aucun encodeur retenu : tout rendu est logiciel.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.available.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::domain::{Crf, RateControl};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn h264() -> Result<VideoCodec, Box<dyn StdError>> {
        Ok(VideoCodec::H264(RateControl::Crf(Crf::new(18)?)))
    }

    #[test]
    fn the_default_has_no_encoder_and_picks_none() -> TestResult {
        let none = HardwareEncoders::default();
        assert!(none.is_empty());
        assert_eq!(none.pick(h264()?), None);
        Ok(())
    }

    /// Ce qu'une sonde passée a gardé se relit (SV-417) : les noms
    /// connus dans leur ordre, un nom qu'aucun candidat ne porte oublié.
    #[test]
    fn kept_names_read_back_and_an_unknown_one_is_forgotten() {
        let names = ["hevc_nvenc", "inconnu", "h264_qsv"].map(String::from);
        let read = HardwareEncoders::from_names(&names);
        assert_eq!(read.names(), ["hevc_nvenc", "h264_qsv"]);
    }

    #[test]
    fn pick_takes_the_first_retained_encoder_of_the_codec() -> TestResult {
        let hardware = HardwareEncoders {
            available: vec![
                HardwareEncoder::HevcNvenc,
                HardwareEncoder::H264Qsv,
                HardwareEncoder::H264Amf,
            ],
        };
        assert!(!hardware.is_empty());
        assert_eq!(hardware.pick(h264()?), Some(HardwareEncoder::H264Qsv));
        assert_eq!(
            hardware.pick(VideoCodec::H265(RateControl::BitrateKbps(
                8_000.try_into()?
            ))),
            Some(HardwareEncoder::HevcNvenc),
            "le réglage de qualité ne compte pas, le codec seul"
        );
        assert_eq!(
            hardware.pick(VideoCodec::ProResProxy),
            None,
            "aucun candidat ne produit ProRes"
        );
        Ok(())
    }
}
