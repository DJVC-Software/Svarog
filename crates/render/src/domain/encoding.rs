//! Ce qu'est un encodage : le codec vidéo et sa qualité, le codec audio,
//! le conteneur. Les presets nommés en sont des valeurs fixées
//! (`presets.rs`) ; [`OutputPreset::Custom`](super::OutputPreset::Custom)
//! en reçoit une de l'appelant. Tout est fermé : on n'expose pas les deux
//! cents options de x264, seulement ce qui distingue une sortie d'une
//! autre.
//!
//! La qualité — CRF ou débit — est portée par le codec qui la lit, pas par
//! l'encodage : `ProRes` fixe la sienne par profil, et un débit à côté de
//! lui serait un état sans sens (docs/INGENIERIE.md § 3.4). Même règle
//! pour la paire codec/conteneur : le muxer MP4 de ffmpeg n'écrit pas
//! `ProRes` (« codec not currently supported in container », mesuré sur
//! ffmpeg 9), et [`Encoding::new`] la refuse plutôt que de laisser le
//! lancement échouer. Les autres paires s'écrivent, PCM en MP4 compris.

use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use super::crf::Crf;
use super::error::Error;

/// Un encodage complet, tel que ffmpeg le reçoit en arguments
/// (`presets.rs`).
///
/// Un type construit est un type valide (docs/INGENIERIE.md § 3.4) :
/// [`Encoding::new`] refuse la paire codec/conteneur que ffmpeg n'écrit
/// pas, et la relecture passe par lui. Sérialisé champ à champ ; les
/// variantes sous leur nom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Fields", into = "Fields")]
pub struct Encoding {
    video: VideoCodec,
    audio: AudioCodec,
    container: Container,
}

impl Encoding {
    /// `video` et `audio` dans `container`.
    ///
    /// `const` : la table des presets (`presets.rs`) en fait des
    /// constantes, évaluées à la compilation.
    ///
    /// # Errors
    ///
    /// [`Error::IncompatibleContainer`] pour `ProRes` en MP4, et pour FFV1
    /// hors de Matroska, le seul conteneur où le pré-rendu d'un bloc
    /// s'écrit.
    pub const fn new(
        video: VideoCodec,
        audio: AudioCodec,
        container: Container,
    ) -> Result<Self, Error> {
        if matches!(
            (video, container),
            (VideoCodec::ProResProxy, Container::Mp4)
                | (VideoCodec::Ffv1, Container::Mp4 | Container::Mov)
        ) {
            return Err(Error::IncompatibleContainer {
                codec: video,
                container,
            });
        }
        Ok(Self {
            video,
            audio,
            container,
        })
    }

    /// Codec vidéo, avec sa qualité quand il en prend une.
    #[must_use]
    pub const fn video(&self) -> VideoCodec {
        self.video
    }

    /// Codec audio.
    #[must_use]
    pub const fn audio(&self) -> AudioCodec {
        self.audio
    }

    /// Conteneur ; c'est lui qui décide, pas l'extension du fichier.
    #[must_use]
    pub const fn container(&self) -> Container {
        self.container
    }
}

/// Codec vidéo, et comment sa qualité se règle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoCodec {
    /// H.264 par `libx264`, 4:2:0 8 bits : ce que tout lecteur décode.
    H264(RateControl),
    /// H.265 par `libx265`, 4:2:0 8 bits. Sans `-tag:v hvc1` : `YouTube`
    /// n'en a pas besoin, `QuickTime` si — hors périmètre du MVP.
    H265(RateControl),
    /// Apple `ProRes` proxy par `prores_ks`, 4:2:2 10 bits. La qualité est
    /// celle du profil : ni CRF ni débit.
    ProResProxy,
    /// FFV1 en BGRA, sans perte et avec l'alpha : le pré-rendu d'un bloc
    /// imbriqué (SV-525), que le montage relit comme une source.
    Ffv1,
}

impl VideoCodec {
    /// Vrai pour le codec qui garde l'alpha : son rendu laisse
    /// transparent ce que la piste du fond ne couvre pas.
    #[must_use]
    pub const fn keeps_alpha(self) -> bool {
        matches!(self, Self::Ffv1)
    }
}

/// Comment `libx264` et `libx265` règlent leur qualité.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RateControl {
    /// Qualité constante : la taille suit le contenu, sans deuxième passe.
    Crf(Crf),
    /// Débit moyen visé, en kbit/s.
    BitrateKbps(NonZeroU32),
}

/// Codec audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum AudioCodec {
    /// AAC-LC par l'encodeur natif de ffmpeg, au débit donné en kbit/s.
    Aac {
        /// Débit, en kbit/s.
        kbps: NonZeroU32,
    },
    /// PCM 16 bits petit-boutiste (`pcm_s16le`) : aucune perte de plus,
    /// ce qu'un autre logiciel de montage relit tel quel.
    Pcm16,
}

/// Conteneur du fichier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Container {
    /// MP4 : ce que `YouTube` recommande et que tout lecteur ouvre.
    Mp4,
    /// `QuickTime` : le conteneur natif de `ProRes`.
    Mov,
    /// Matroska : tout codec y entre, sans index à déplacer.
    Mkv,
}

/// Ce qui s'écrit d'un [`Encoding`] : ses trois champs, sous le nom du
/// type ; la relecture passe par [`Encoding::new`].
#[derive(Serialize, Deserialize)]
#[serde(rename = "Encoding", deny_unknown_fields)]
struct Fields {
    video: VideoCodec,
    audio: AudioCodec,
    container: Container,
}

impl From<Encoding> for Fields {
    fn from(encoding: Encoding) -> Self {
        Self {
            video: encoding.video,
            audio: encoding.audio,
            container: encoding.container,
        }
    }
}

impl TryFrom<Fields> for Encoding {
    type Error = Error;

    fn try_from(fields: Fields) -> Result<Self, Error> {
        Self::new(fields.video, fields.audio, fields.container)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn kbps(value: u32) -> Result<NonZeroU32, Box<dyn StdError>> {
        Ok(NonZeroU32::new(value).ok_or("débit nul")?)
    }

    /// Message du refus à la relecture ; un encodage accepté se lit dans
    /// l'assertion.
    fn refused(json: &str) -> Result<Encoding, String> {
        serde_json::from_str::<Encoding>(json).map_err(|error| error.to_string())
    }

    #[test]
    fn an_encoding_is_written_field_by_field_and_round_trips() -> TestResult {
        let encoding = Encoding::new(
            VideoCodec::H264(RateControl::Crf(Crf::new(18)?)),
            AudioCodec::Aac { kbps: kbps(192)? },
            Container::Mp4,
        )?;
        let json = serde_json::to_string(&encoding)?;
        assert_eq!(
            json,
            r#"{"video":{"H264":{"Crf":18}},"audio":{"Aac":{"kbps":192}},"container":"Mp4"}"#
        );
        assert_eq!(serde_json::from_str::<Encoding>(&json)?, encoding);
        Ok(())
    }

    #[test]
    fn a_bit_rate_and_a_profile_codec_are_written_under_their_names() -> TestResult {
        let encoding = Encoding::new(
            VideoCodec::H265(RateControl::BitrateKbps(kbps(8_000)?)),
            AudioCodec::Pcm16,
            Container::Mkv,
        )?;
        let json = serde_json::to_string(&encoding)?;
        assert_eq!(
            json,
            r#"{"video":{"H265":{"BitrateKbps":8000}},"audio":"Pcm16","container":"Mkv"}"#
        );
        assert_eq!(serde_json::from_str::<Encoding>(&json)?, encoding);
        assert_eq!(
            serde_json::to_string(&VideoCodec::ProResProxy)?,
            r#""ProResProxy""#,
            "un codec sans réglage de qualité s'écrit par son seul nom"
        );
        Ok(())
    }

    #[test]
    fn prores_in_mp4_is_refused_at_construction_and_on_reading() {
        let refusal = Encoding::new(VideoCodec::ProResProxy, AudioCodec::Pcm16, Container::Mp4)
            .map_or_else(|error| error.to_string(), |ok| format!("accepté : {ok:?}"));
        assert_eq!(
            refusal,
            "codec ProResProxy en conteneur Mp4 : ffmpeg ne l'écrit pas"
        );
        assert!(
            refused(r#"{"video":"ProResProxy","audio":"Pcm16","container":"Mp4"}"#)
                .is_err_and(|message| message.starts_with("codec ProResProxy en conteneur Mp4")),
            "la relecture passe par le même refus que la construction"
        );
    }

    #[test]
    fn prores_is_accepted_in_mov_and_in_mkv() -> TestResult {
        for container in [Container::Mov, Container::Mkv] {
            let encoding = Encoding::new(VideoCodec::ProResProxy, AudioCodec::Pcm16, container)?;
            assert_eq!(encoding.container(), container);
        }
        Ok(())
    }

    #[test]
    fn json_refuses_a_crf_above_fifty_one() {
        assert!(
            refused(r#"{"video":{"H264":{"Crf":52}},"audio":"Pcm16","container":"Mp4"}"#)
                .is_err_and(|message| message.starts_with("CRF 52 : attendu au plus 51")),
            "un encodage relu est aussi borné qu'un encodage construit"
        );
    }

    #[test]
    fn json_refuses_a_zero_video_bit_rate() {
        assert!(
            refused(r#"{"video":{"H264":{"BitrateKbps":0}},"audio":"Pcm16","container":"Mp4"}"#)
                .is_err(),
            "un débit nul n'encode rien"
        );
    }

    #[test]
    fn json_refuses_a_zero_audio_bit_rate() {
        assert!(
            refused(r#"{"video":"ProResProxy","audio":{"Aac":{"kbps":0}},"container":"Mov"}"#)
                .is_err(),
            "un débit audio nul n'encode rien non plus"
        );
    }

    #[test]
    fn json_refuses_an_unknown_encoding_field() {
        assert!(
            refused(r#"{"video":"ProResProxy","audio":"Pcm16","container":"Mov","preset":"slow"}"#)
                .is_err_and(|message| message.starts_with("unknown field `preset`")),
            "le préréglage de x264 n'est pas une option de l'encodage"
        );
    }

    #[test]
    fn json_refuses_an_unknown_audio_field() {
        assert!(
            refused(r#"{"video":"ProResProxy","audio":{"Aac":{"kbps":192,"channels":2}},"container":"Mov"}"#)
                .is_err_and(|message| message.starts_with("unknown field `channels`")),
            "les canaux sont ceux de la timeline, pas de l'encodage"
        );
    }
}
