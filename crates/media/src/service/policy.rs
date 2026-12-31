//! Ce que l'import produit d'un média, en plus de le sonder et de
//! l'indexer. Une politique par moteur, reçue par construction ; ce
//! qu'elle décide, et ce que le port décide à sa place, est la doc
//! d'[`ImportPolicy`].

use crate::domain::MediaInfo;

/// Ce que l'import produit d'un média.
///
/// # Politique de proxy
///
/// Aperçu et transcription lisent un proxy, seul le rendu final touche la
/// source (docs/INGENIERIE.md § 4.3). Deux politiques, qui se lisent
/// séparément :
///
/// - *Quand* un média reçoit un proxy est celle-ci, celle du service :
///   [`ProxyRule::Never`], [`ProxyRule::WhenLargerThan`] sur les lignes du
///   premier flux vidéo — 1080 par défaut, « toute source > 1080p reçoit
///   un proxy » —, ou [`ProxyRule::Always`] pour un codec lourd à décoder.
///   Un média sans image n'en a jamais : la transcription lit son extrait
///   audio.
/// - *Comment* il est fait est la [`crate::ProxyPolicy`] de l'adaptateur :
///   540 lignes, `libx264` en `crf` 28 et `veryfast`, `yuv420p`, audio
///   recopié ([`crate::ProxyAudio::Copy`]) ou en AAC
///   ([`crate::ProxyAudio::Aac128`]). Une source qui a moins de lignes que
///   la politique garde les siennes : un proxy ne s'agrandit pas.
///
/// Demander un proxy au-delà de 720 lignes et le produire en 540 est
/// cohérent. Le chemin rendu par le cache s'enregistre dans l'entrée par
/// [`crate::MediaIndex::set_proxy`] ; [`crate::MediaService::frame_at`] le
/// redemande au cache à chaque image — qui le refait s'il l'a évincé — et
/// lit la source pour [`crate::FrameSize::Native`], ou quand l'entrée n'a
/// pas de proxy, quelle que soit la classe demandée : une 1080p sous la
/// politique par défaut, tout média sous [`ProxyRule::Never`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportPolicy {
    /// Quand demander un proxy.
    pub proxy: ProxyRule,
    /// Produire la vignette des médias qui ont une image.
    pub thumbnails: bool,
}

/// Quand un média reçoit un proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyRule {
    /// Jamais : aperçu et transcription liront la source.
    Never,
    /// Quand le premier flux vidéo a plus de `height` lignes ; une source
    /// qui n'en a pas plus n'a rien à gagner à être réencodée.
    WhenLargerThan {
        /// Lignes au-delà desquelles un proxy est demandé.
        height: u32,
    },
    /// Pour toute source qui a une image, même plus petite que le proxy :
    /// un codec lourd à décoder le justifie.
    Always,
}

impl Default for ImportPolicy {
    /// Un proxy au-delà de 1080 lignes et une vignette par média :
    /// docs/INGENIERIE.md § 4.3, « toute source > 1080p reçoit un proxy
    /// 540p ». 1080 est le seuil ; 540, la hauteur du proxy, est celle de
    /// la [`crate::ProxyPolicy`] du port.
    fn default() -> Self {
        Self {
            proxy: ProxyRule::WhenLargerThan { height: 1080 },
            thumbnails: true,
        }
    }
}

impl ImportPolicy {
    /// La politique demande-t-elle un proxy pour une source décrite par
    /// `info` ?
    ///
    /// Jamais pour une image fixe : le proxy réencoderait sa durée
    /// nominale entière (`domain/still.rs`).
    pub(super) fn wants_proxy(self, info: &MediaInfo) -> bool {
        let Some(height) = info.video_height().filter(|_| !info.is_still()) else {
            return false;
        };
        match self.proxy {
            ProxyRule::Never => false,
            ProxyRule::WhenLargerThan { height: limit } => height > limit,
            ProxyRule::Always => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{FrameRate, Timecode};

    use crate::domain::Stream;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn video(height: u32) -> Stream {
        Stream::Video {
            codec: "h264".to_owned(),
            width: height * 16 / 9,
            height,
            frame_rate: FrameRate::FPS_25,
            pixel_format: "yuv420p".to_owned(),
            color: None,
        }
    }

    fn audio() -> Stream {
        Stream::Audio {
            codec: "aac".to_owned(),
            sample_rate: 48_000,
            channels: 2,
            layout: Some("stereo".to_owned()),
            language: None,
        }
    }

    fn info(streams: Vec<Stream>) -> Result<MediaInfo, Box<dyn StdError>> {
        Ok(MediaInfo {
            container: "mov,mp4".to_owned(),
            duration: Timecode::new(90, 1)?,
            streams,
            sequence: None,
        })
    }

    fn policy(proxy: ProxyRule) -> ImportPolicy {
        ImportPolicy {
            proxy,
            thumbnails: false,
        }
    }

    #[test]
    fn the_default_policy_asks_a_proxy_above_1080_lines_and_a_thumbnail() -> TestResult {
        // Les valeurs de docs/INGENIERIE.md § 4.3, pas les constantes que
        // le code lit : une 1080p s'en passe, une 4K en reçoit un.
        let policy = ImportPolicy::default();
        assert_eq!(policy.proxy, ProxyRule::WhenLargerThan { height: 1080 });
        assert!(policy.thumbnails);
        assert!(!policy.wants_proxy(&info(vec![video(1080)])?));
        assert!(policy.wants_proxy(&info(vec![video(2160)])?));
        Ok(())
    }

    #[test]
    fn larger_than_compares_the_lines_of_the_first_video_stream_strictly() -> TestResult {
        let rule = policy(ProxyRule::WhenLargerThan { height: 540 });
        assert!(rule.wants_proxy(&info(vec![audio(), video(2160)])?));
        assert!(rule.wants_proxy(&info(vec![video(720)])?));
        assert!(
            !rule.wants_proxy(&info(vec![video(540)])?),
            "égal : pas plus"
        );
        assert!(
            !rule.wants_proxy(&info(vec![video(480), video(2160)])?),
            "le premier flux"
        );
        Ok(())
    }

    #[test]
    fn never_and_always_ignore_the_lines_but_a_media_without_image_never_gets_one() -> TestResult {
        assert!(!policy(ProxyRule::Never).wants_proxy(&info(vec![video(2160)])?));
        assert!(policy(ProxyRule::Always).wants_proxy(&info(vec![video(240)])?));
        for rule in [
            ProxyRule::Never,
            ProxyRule::WhenLargerThan { height: 0 },
            ProxyRule::Always,
        ] {
            assert!(!policy(rule).wants_proxy(&info(vec![audio()])?), "{rule:?}");
        }
        Ok(())
    }
}
