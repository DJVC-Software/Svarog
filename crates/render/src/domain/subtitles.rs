//! Ce qu'un rendu fait des sous-titres : un fichier `.srt` livré à côté de
//! la sortie, ou incrusté dans l'image.
//!
//! La timeline n'en porte pas : une piste [`TrackKind::Subtitle`] n'a rien
//! que le compilateur puisse lire, et le fichier arrive avec la demande de
//! rendu ([`RenderOutput`](super::RenderOutput)), comme l'outil MCP
//! `subtitles_set` (SV-147) le posera. Incrustés, ils passent par le filtre
//! `subtitles` de ffmpeg, qui lit un script ASS : la conversion depuis le
//! SRT est celle d'`ass.rs`, et le style ci-dessous est ce qu'elle écrit
//! dans sa ligne `Style:`.
//!
//! [`TrackKind::Subtitle`]: svarog_timeline::TrackKind::Subtitle

use std::num::NonZeroU32;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use svarog_timeline::{CaptionHeight, Karaoke, TextPreset};

/// Les sous-titres d'un rendu : le fichier, et ce qu'on en fait.
///
/// Tout se sérialise par `derive` : c'est la forme que le serveur MCP
/// lira dans une demande de rendu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subtitles {
    /// Fichier `.srt` à livrer ou à incruster.
    pub source: PathBuf,
    /// Livrés à côté de la sortie, ou incrustés dans l'image.
    pub mode: SubtitleMode,
}

/// Ce que le rendu fait du fichier de sous-titres.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtitleMode {
    /// Le `.srt` copié à côté du fichier de sortie, sous son nom
    /// ([`RenderOutput::sidecar_path`](super::RenderOutput::sidecar_path)) :
    /// l'image n'est pas touchée, c'est le lecteur qui affiche ou non. La
    /// copie elle-même écrit sur le disque : elle appartient à
    /// l'adaptateur (SV-079), pas au compilateur, qui est du code pur.
    Sidecar,
    /// Incrustés dans l'image par le filtre `subtitles` de ffmpeg, au
    /// style donné : l'image porte le texte, aucun lecteur n'a à le
    /// savoir.
    BurnIn {
        /// Police, taille et marge du texte incrusté.
        style: AssStyle,
    },
}

/// Style d'un sous-titre incrusté : ce que porte la ligne `Style:` du
/// script ASS.
///
/// La taille et la marge sont en pixels de l'image rendue : la conversion
/// écrit `PlayResX`/`PlayResY` à la résolution qu'on lui donne, pour que
/// libass n'ait rien à mettre à l'échelle — sans elles, il ramènerait
/// tout à une hauteur de 288 et la taille ne voudrait plus rien dire. Le
/// nom de police est celui que libass cherche auprès de fontconfig ;
/// introuvable, il en prend une autre plutôt que de n'écrire rien.
///
/// Champs publics, comme ceux du domaine. Une virgule ou un saut de ligne
/// dans le nom découperait la ligne `Style:`, que libass relit champ par
/// champ : la conversion le refuse
/// ([`Error::SubtitleFontName`](super::Error::SubtitleFontName)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssStyle {
    /// Nom de la police.
    pub font: String,
    /// Hauteur de la police, en pixels de l'image rendue.
    pub size: NonZeroU32,
    /// Distance entre le bas du texte et le bas de l'image, en pixels.
    pub margin: u32,
    /// Modèle de style du texte (SV-423), que la ligne `Style:` écrit ;
    /// absent, le blanc contouré de noir d'avant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<TextPreset>,
    /// Le surlignage mot à mot (SV-424), que les lignes `Dialogue:`
    /// écrivent (`ass/karaoke.rs`) ; absent, une ligne par réplique.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub karaoke: Option<Karaoke>,
    /// Les hauteurs par passage (SV-486), qu'une réplique prend pour toute
    /// sa durée ; hors d'elles, `margin`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<CaptionHeight>,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Style de référence : 48 px de haut, 40 px des bords.
    fn style() -> Result<AssStyle, Box<dyn StdError>> {
        Ok(AssStyle {
            positions: Vec::new(),
            font: "DejaVu Sans".to_owned(),
            size: NonZeroU32::new(48).ok_or("taille nulle")?,
            margin: 40,
            preset: None,
            karaoke: None,
        })
    }

    #[test]
    fn a_sidecar_request_is_written_by_the_name_of_its_mode_and_round_trips() -> TestResult {
        let subtitles = Subtitles {
            source: PathBuf::from("sr.srt"),
            mode: SubtitleMode::Sidecar,
        };
        let json = serde_json::to_string(&subtitles)?;
        assert_eq!(json, r#"{"source":"sr.srt","mode":"Sidecar"}"#);
        assert_eq!(serde_json::from_str::<Subtitles>(&json)?, subtitles);
        Ok(())
    }

    #[test]
    fn a_burn_in_request_carries_its_style_and_round_trips() -> TestResult {
        let subtitles = Subtitles {
            source: PathBuf::from("sr.srt"),
            mode: SubtitleMode::BurnIn { style: style()? },
        };
        let json = serde_json::to_string(&subtitles)?;
        assert_eq!(
            json,
            concat!(
                r#"{"source":"sr.srt","mode":{"BurnIn":{"style":"#,
                r#"{"font":"DejaVu Sans","size":48,"margin":40}}}}"#
            )
        );
        assert_eq!(serde_json::from_str::<Subtitles>(&json)?, subtitles);
        Ok(())
    }

    #[test]
    fn json_refuses_an_unknown_field_a_zero_size_and_an_unknown_mode() {
        let refused = serde_json::from_str::<Subtitles>(
            r#"{"source":"sr.srt","mode":"Sidecar","language":"sr"}"#,
        );
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `language`")),
            "la langue est celle du fichier, pas de la demande de rendu"
        );
        let refused = serde_json::from_str::<AssStyle>(r#"{"font":"Arial","size":0,"margin":0}"#);
        assert!(
            refused.is_err(),
            "une police de hauteur nulle n'écrirait rien"
        );
        let refused = serde_json::from_str::<SubtitleMode>(r#""Embedded""#);
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown variant")),
            "les modes sont fermés : à côté ou incrustés"
        );
    }
}
