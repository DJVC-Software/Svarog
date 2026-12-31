//! Ce qu'un rendu écrit : un fichier, dans une forme nommée.
//!
//! Les cibles sont `YouTube` en 1080p et en 4K ; on n'expose pas les deux
//! cents options de x264. Un preset nomme la forme ; ce qu'elle vaut en
//! encodage est la table de `presets.rs`, et
//! [`OutputPreset::args`](crate::OutputPreset::args) la traduit en
//! arguments ffmpeg. Tout se sérialise par `derive` : c'est la forme que
//! le serveur MCP lira dans une demande de rendu.
//!
//! La préférence pour un encodeur matériel (SV-083) est un champ de la
//! sortie, pas de l'encodage : un preset nommé est une forme fixe
//! (`YouTube1080p` s'écrit par son seul nom, et son [`Encoding`] est une
//! constante), quand la préférence est celle d'une demande de rendu sur
//! un poste donné. Ce qu'elle change aux arguments, l'adaptateur le dit :
//! [`HardwareEncoders::args_for`](crate::HardwareEncoders::args_for).
//!
//! Les sous-titres (SV-077) sont de la sortie pour la même raison : la
//! timeline n'en porte pas, et c'est la demande qui dit quel fichier
//! livrer à côté ou incruster ([`Subtitles`], `subtitles.rs`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::encoding::Encoding;
use super::fit::Fit;
use super::subtitles::{SubtitleMode, Subtitles};

/// Où et comment écrire le rendu.
///
/// Le chemin est celui du fichier final ; c'est
/// [`RenderJob::new`](crate::RenderJob::new) qui refuse un chemin vide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderOutput {
    /// Fichier à écrire ; son extension ne décide de rien, le preset dit le
    /// conteneur (`-f` dans ses arguments).
    pub path: PathBuf,
    /// Forme de la sortie.
    pub preset: OutputPreset,
    /// Encoder par le premier encodeur matériel du poste qui produit le
    /// codec du preset ([`crate::HardwareEncoders`]), s'il y en a un ;
    /// sinon, et par défaut, par l'encodeur logiciel. Absent d'une
    /// demande, faux : une demande écrite avant ce champ se relit telle
    /// quelle.
    #[serde(default)]
    pub prefer_hardware: bool,
    /// Les sous-titres à livrer ou à incruster, s'il y en a. Un champ
    /// absent de la demande vaut `None` — serde le fait d'un `Option`
    /// sans qu'on ait à le dire —, et une demande écrite avant ce champ
    /// se relit donc telle quelle.
    pub subtitles: Option<Subtitles>,
    /// Ce qu'un projet d'un autre cadre que celui du preset devient
    /// (SV-445, `fit.rs`). Absent d'une demande, [`Fit::Exact`], que la
    /// sortie n'écrit pas : une demande d'avant ce champ s'écrit et se
    /// relit telle quelle.
    #[serde(default, skip_serializing_if = "Fit::is_exact")]
    pub fit: Fit,
}

impl RenderOutput {
    /// Où va le `.srt` livré à côté du rendu : le chemin de sortie sous
    /// l'extension `srt`. `None` sans sous-titres, et `None` quand ils
    /// sont incrustés — l'image les porte alors, aucun fichier ne les
    /// accompagne.
    ///
    /// Le chemin seulement : la copie écrit sur le disque, et c'est
    /// l'affaire de l'adaptateur (SV-079).
    #[must_use]
    pub fn sidecar_path(&self) -> Option<PathBuf> {
        match self.subtitles.as_ref()?.mode {
            SubtitleMode::Sidecar => Some(self.path.with_extension("srt")),
            SubtitleMode::BurnIn { .. } => None,
        }
    }
}

/// Forme d'une sortie : nommée, ou sur mesure.
///
/// Sérialisée sous le nom de la variante ; `Custom` porte son
/// [`Encoding`]. Les tailles d'image que les noms citent sont l'affaire
/// du graphe de filtres (SV-072), pas des arguments d'encodage : les deux
/// presets `YouTube` encodent de la même façon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputPreset {
    /// H.264 1920 × 1080, AAC, MP4 : ce que `YouTube` recommande en HD.
    YouTube1080p,
    /// H.264 3840 × 2160, AAC, MP4 : ce que `YouTube` recommande en 4K.
    YouTube2160p,
    /// `ProRes` proxy, PCM, `QuickTime` : ce qu'un autre logiciel de
    /// montage reprend sans réencoder.
    ProResProxy,
    /// H.264 1080 × 1920 à débit borné, AAC, MP4 : `TikTok`
    /// (`social.rs`).
    TikTok,
    /// Le même encodage, pour Instagram Reels.
    Reels,
    /// Le même encodage, pour `YouTube` Shorts.
    Shorts,
    /// Le même encodage en 1080 × 1080 : le carré des fils d'actualité.
    Square1080,
    /// L'encodage que l'appelant donne, parmi les codecs et conteneurs
    /// fermés d'[`Encoding`].
    Custom(Encoding),
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::NonZeroU32;

    use crate::domain::{AudioCodec, Container, Crf, RateControl, VideoCodec};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_preset_is_written_by_its_name_and_round_trips() -> TestResult {
        let output = RenderOutput {
            path: PathBuf::from("final.mp4"),
            preset: OutputPreset::YouTube1080p,
            prefer_hardware: false,
            subtitles: None,
            fit: Fit::Exact,
        };
        let json = serde_json::to_string(&output)?;
        assert_eq!(
            json,
            r#"{"path":"final.mp4","preset":"YouTube1080p","prefer_hardware":false,"subtitles":null}"#
        );
        assert_eq!(serde_json::from_str::<RenderOutput>(&json)?, output);
        assert_eq!(
            serde_json::to_string(&OutputPreset::YouTube2160p)?,
            r#""YouTube2160p""#
        );
        assert_eq!(
            serde_json::to_string(&OutputPreset::ProResProxy)?,
            r#""ProResProxy""#
        );
        Ok(())
    }

    #[test]
    fn a_custom_preset_carries_its_encoding_and_round_trips() -> TestResult {
        let preset = OutputPreset::Custom(Encoding::new(
            VideoCodec::H264(RateControl::Crf(Crf::new(20)?)),
            AudioCodec::Aac {
                kbps: NonZeroU32::new(128).ok_or("débit nul")?,
            },
            Container::Mov,
        )?);
        let json = serde_json::to_string(&preset)?;
        assert_eq!(
            json,
            r#"{"Custom":{"video":{"H264":{"Crf":20}},"audio":{"Aac":{"kbps":128}},"container":"Mov"}}"#
        );
        assert_eq!(serde_json::from_str::<OutputPreset>(&json)?, preset);
        Ok(())
    }

    #[test]
    fn the_hardware_preference_is_false_when_absent_and_round_trips_when_true() -> TestResult {
        let written_before_the_field =
            serde_json::from_str::<RenderOutput>(r#"{"path":"final.mp4","preset":"ProResProxy"}"#)?;
        assert!(
            !written_before_the_field.prefer_hardware,
            "une demande sans le champ encode en logiciel"
        );
        let preferred = RenderOutput {
            path: PathBuf::from("final.mp4"),
            preset: OutputPreset::YouTube2160p,
            prefer_hardware: true,
            subtitles: None,
            fit: Fit::Exact,
        };
        let json = serde_json::to_string(&preferred)?;
        assert_eq!(
            json,
            r#"{"path":"final.mp4","preset":"YouTube2160p","prefer_hardware":true,"subtitles":null}"#
        );
        assert_eq!(serde_json::from_str::<RenderOutput>(&json)?, preferred);
        Ok(())
    }

    /// Sortie en `path`, avec `subtitles` s'il y en a.
    fn output(path: &str, subtitles: Option<Subtitles>) -> RenderOutput {
        RenderOutput {
            path: PathBuf::from(path),
            preset: OutputPreset::YouTube1080p,
            prefer_hardware: false,
            subtitles,
            fit: Fit::Exact,
        }
    }

    /// Les sous-titres `sr.srt` sous `mode`.
    fn subtitles(mode: SubtitleMode) -> Subtitles {
        Subtitles {
            source: PathBuf::from("sous-titres/sr.srt"),
            mode,
        }
    }

    /// Style quelconque : la destination du sidecar n'en dépend pas.
    fn burn_in() -> Result<SubtitleMode, Box<dyn StdError>> {
        Ok(SubtitleMode::BurnIn {
            style: crate::AssStyle {
                positions: Vec::new(),
                font: "DejaVu Sans".to_owned(),
                size: NonZeroU32::new(48).ok_or("taille nulle")?,
                margin: 40,
                preset: None,
                karaoke: None,
            },
        })
    }

    #[test]
    fn the_sidecar_takes_the_name_of_the_output_and_the_srt_extension() {
        let output = output("rendus/final.mp4", Some(subtitles(SubtitleMode::Sidecar)));
        assert_eq!(
            output.sidecar_path(),
            Some(PathBuf::from("rendus/final.srt")),
            "le nom est celui de la sortie, pas celui du fichier source"
        );
    }

    #[test]
    fn a_render_without_subtitles_or_with_burnt_in_ones_has_no_sidecar() -> TestResult {
        assert_eq!(output("final.mp4", None).sidecar_path(), None);
        assert_eq!(
            output("final.mp4", Some(subtitles(burn_in()?))).sidecar_path(),
            None,
            "incrustés, ils sont dans l'image : aucun fichier à côté"
        );
        Ok(())
    }

    #[test]
    fn subtitles_are_absent_when_the_field_is_and_written_whole_when_present() -> TestResult {
        let written_before_the_field = serde_json::from_str::<RenderOutput>(
            r#"{"path":"final.mp4","preset":"ProResProxy","prefer_hardware":false}"#,
        )?;
        assert!(
            written_before_the_field.subtitles.is_none(),
            "une demande sans le champ ne livre aucun sous-titre"
        );
        let with_subtitles = output("final.mp4", Some(subtitles(SubtitleMode::Sidecar)));
        let json = serde_json::to_string(&with_subtitles)?;
        assert_eq!(
            json,
            concat!(
                r#"{"path":"final.mp4","preset":"YouTube1080p","prefer_hardware":false,"#,
                r#""subtitles":{"source":"sous-titres/sr.srt","mode":"Sidecar"}}"#
            )
        );
        assert_eq!(serde_json::from_str::<RenderOutput>(&json)?, with_subtitles);
        Ok(())
    }

    #[test]
    fn json_refuses_an_unknown_field_and_an_unknown_preset() {
        let refused = serde_json::from_str::<RenderOutput>(
            r#"{"path":"final.mp4","preset":"YouTube1080p","overwrite":true}"#,
        );
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `overwrite`")),
            "écraser une sortie n'est pas une option de la demande"
        );
        let refused = serde_json::from_str::<OutputPreset>(r#""YouTube720p""#);
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown variant")),
            "les formes sont fermées : une autre passe par Custom"
        );
    }
}
