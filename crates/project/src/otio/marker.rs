//! Un marqueur de la timeline en `Marker.2`, posé sur la pile des pistes.
//!
//! OTIO accroche un marqueur à un item ; un marqueur svarog appartient à
//! la timeline, toutes pistes confondues : c'est la pile racine, `tracks`,
//! qui le porte, à l'instant même du montage — `otiotool` l'y dit
//! « global ». `marked_range` a une durée nulle, un marqueur est un
//! instant ; `color` est l'un des noms qu'OTIO connaît, les huit teintes
//! svarog y sont toutes ; `comment` reçoit la note, vide sans elle.

use serde::Serialize;
use serde_json::Value;
use svarog_timeline::{FrameRate, MarkerColor, MarkerId};

use super::metadata;
use super::time::TimeRange;
use crate::error::Error;

/// `Marker.2`.
#[derive(Debug, Serialize)]
pub(super) struct Marker {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    metadata: Value,
    name: String,
    color: &'static str,
    marked_range: TimeRange,
    comment: String,
}

/// Ce qu'OTIO ne porte pas : l'identifiant.
#[derive(Serialize)]
struct MarkerMeta {
    id: MarkerId,
}

/// Le marqueur `marker`, à sa position sur la grille.
///
/// # Errors
///
/// [`Error::OtioTime`] si la position ne tient pas sur la grille.
pub(super) fn export(marker: &svarog_timeline::Marker, grid: FrameRate) -> Result<Marker, Error> {
    Ok(Marker {
        schema: "Marker.2",
        metadata: metadata(MarkerMeta { id: marker.id })?,
        name: marker.label.clone(),
        color: color(marker.color),
        marked_range: TimeRange::instant(marker.at, grid)
            .map_err(|source| Error::OtioTime { source })?,
        comment: marker.note.clone().unwrap_or_default(),
    })
}

/// Le nom OTIO de la teinte.
const fn color(color: MarkerColor) -> &'static str {
    match color {
        MarkerColor::Red => "RED",
        MarkerColor::Orange => "ORANGE",
        MarkerColor::Yellow => "YELLOW",
        MarkerColor::Green => "GREEN",
        MarkerColor::Cyan => "CYAN",
        MarkerColor::Blue => "BLUE",
        MarkerColor::Purple => "PURPLE",
        MarkerColor::White => "WHITE",
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use serde_json::json;
    use svarog_timeline::{IdGen, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_marker_is_an_instant_with_its_label_colour_note_and_id() -> TestResult {
        let mut ids = IdGen::new();
        let marker = svarog_timeline::Marker {
            id: ids.fresh()?,
            at: Timecode::new(2, 1)?,
            label: "Vérifier la voix".to_owned(),
            color: MarkerColor::Red,
            note: Some("trop vite".to_owned()),
        };
        let written = serde_json::to_value(export(&marker, FrameRate::FPS_25)?)?;
        assert_eq!(
            written,
            json!({
                "OTIO_SCHEMA": "Marker.2",
                "metadata": {"svarog": {"id": 0}},
                "name": "Vérifier la voix",
                "color": "RED",
                "marked_range": {
                    "OTIO_SCHEMA": "TimeRange.1",
                    "start_time": {"OTIO_SCHEMA": "RationalTime.1", "rate": 25, "value": 50},
                    "duration": {"OTIO_SCHEMA": "RationalTime.1", "rate": 25, "value": 0}
                },
                "comment": "trop vite"
            })
        );
        Ok(())
    }

    #[test]
    fn a_marker_without_a_note_has_an_empty_comment() -> TestResult {
        let mut ids = IdGen::new();
        let marker = svarog_timeline::Marker {
            id: ids.fresh()?,
            at: Timecode::new(0, 1)?,
            label: String::new(),
            color: MarkerColor::White,
            note: None,
        };
        let written = serde_json::to_value(export(&marker, FrameRate::FPS_25)?)?;
        assert_eq!(written["comment"], json!(""));
        assert_eq!(written["color"], json!("WHITE"));
        Ok(())
    }
}
