//! La sortie de `ffprobe -print_format json -show_format -show_streams`,
//! telle quelle, dans des structures privées.
//!
//! Tolérantes par construction : serde ignore les champs inconnus (aucun
//! `deny_unknown_fields`), et tout champ que ffprobe peut ne pas imprimer est
//! `Option` — en JSON, un champ « N/A » n'est pas écrit, et la liste des
//! champs varie d'une version à l'autre. Les nombres que ffprobe écrit entre
//! guillemets (`sample_rate`, `duration`) restent des chaînes ici : la
//! conversion (`convert.rs`) les lit sans passer par un flottant.

use serde::Deserialize;

/// Racine : un objet `format` et un tableau `streams`.
#[derive(Debug, Deserialize)]
pub(super) struct Output {
    pub format: Format,
    #[serde(default)]
    pub streams: Vec<RawStream>,
}

/// Le conteneur.
#[derive(Debug, Deserialize)]
pub(super) struct Format {
    /// Nom du démultiplexeur, avec ses alias : `mov,mp4,m4a,3gp,3g2,mj2`.
    pub format_name: String,
    /// Secondes en décimal, `"10.000000"` ; absente quand le conteneur ne la
    /// connaît pas (flux élémentaire brut).
    pub duration: Option<String>,
}

/// Un flux, tous types confondus : ffprobe imprime les mêmes clés pour la
/// vidéo et l'audio et laisse vides celles qui ne s'appliquent pas.
#[derive(Debug, Deserialize)]
pub(super) struct RawStream {
    #[serde(default)]
    pub index: u32,
    pub codec_type: Option<String>,
    pub codec_name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// `"25/1"`, `"30000/1001"` ; `"0/0"` sur un flux audio.
    pub r_frame_rate: Option<String>,
    pub pix_fmt: Option<String>,
    pub color_range: Option<String>,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    /// Entre guillemets dans le JSON : `"48000"`.
    pub sample_rate: Option<String>,
    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
    #[serde(default)]
    pub disposition: Disposition,
    #[serde(default)]
    pub tags: Tags,
}

/// Drapeaux du flux ; seul `attached_pic` compte ici (pochette d'un mp3 ou
/// d'un m4a : une image dans un flux vidéo, rien à jouer).
#[derive(Debug, Default, Deserialize)]
pub(super) struct Disposition {
    #[serde(default)]
    pub attached_pic: u8,
}

/// Métadonnées du flux ; seule la langue remonte au domaine.
#[derive(Debug, Default, Deserialize)]
pub(super) struct Tags {
    pub language: Option<String>,
}

/// Lit le JSON de stdout.
///
/// # Errors
///
/// L'erreur de serde si ce n'est pas la sortie de `ffprobe` : stdout tronqué
/// à la limite de capture, ou un autre programme sous ce nom.
pub(super) fn parse(stdout: &[u8]) -> Result<Output, serde_json::Error> {
    serde_json::from_slice(stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_fields_and_missing_optional_ones_are_tolerated() -> Result<(), serde_json::Error> {
        let output = parse(
            br#"{
                "streams": [{ "index": 3, "codec_type": "data", "nb_frames": "12", "disposition": { "default": 1 } }],
                "format": { "format_name": "wav", "probe_score": 99 },
                "library_versions": []
            }"#,
        )?;
        assert_eq!(output.format.format_name, "wav");
        assert_eq!(output.format.duration, None);
        assert_eq!(output.streams.len(), 1);
        assert_eq!(output.streams[0].index, 3);
        assert_eq!(output.streams[0].codec_type.as_deref(), Some("data"));
        assert_eq!(output.streams[0].disposition.attached_pic, 0);
        assert_eq!(output.streams[0].tags.language, None);
        Ok(())
    }

    #[test]
    fn a_missing_streams_array_is_an_empty_one_but_format_is_required() {
        assert!(
            parse(br#"{ "format": { "format_name": "wav" } }"#).is_ok_and(|o| o.streams.is_empty())
        );
        assert!(parse(b"{ }").is_err(), "le `{{ }}` d'un ffprobe en échec");
        assert!(parse(b"").is_err());
    }
}
