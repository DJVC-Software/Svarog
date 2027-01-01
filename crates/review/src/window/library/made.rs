//! Ce que la ligne d'un média généré dit de plus (SV-513) : sa nature lue
//! à la sortie de son générateur, et non au nom d'un fichier qu'il n'a pas
//! toujours, puis l'extension qui le génère et où en est sa génération.

use super::row::{Kind, detail};
use crate::domain::{Making, Medium};

/// La nature de `medium` : celle que son générateur produit, vidéo pour
/// un bloc imbriqué (SV-525), sinon celle que son nom dit.
pub(super) fn kind(medium: &Medium) -> Kind {
    if medium.nested.is_some() {
        return Kind::Video;
    }
    let Some(made) = &medium.generated else {
        return Kind::of(medium.name.as_deref().unwrap_or(&medium.id));
    };
    match made.output.as_str() {
        "video" | "video_alpha" => Kind::Video,
        "audio" => Kind::Audio,
        "image" => Kind::Image,
        _ => Kind::Other,
    }
}

/// Ce que la ligne de `medium` dit sous son nom : sa nature et sa durée,
/// puis, généré, son extension et l'état de sa génération.
pub(super) fn said(medium: &Medium) -> String {
    let kind = kind(medium);
    let plain = detail(kind, medium.duration);
    let Some(made) = &medium.generated else {
        return plain;
    };
    let state = match &made.making {
        Making::Ready => String::new(),
        Making::Generating { permille, .. } => format!(" · en cours {} %", permille / 10),
        Making::Failed(_) => " · échec".to_owned(),
        Making::NeverGenerated => " · pas encore généré".to_owned(),
        Making::Stale => " · autre recette".to_owned(),
    };
    format!("{plain} · {}{state}", made.extension)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use svarog_timeline::Timecode;

    use super::*;
    use crate::domain::Generation;

    fn medium(output: &str, making: Making) -> Result<Medium, Box<dyn std::error::Error>> {
        let duration = Timecode::new(5, 1)?;
        let made = Generation {
            extension: "graphes".into(),
            generator: "barres".into(),
            title: Some("Barres".into()),
            output: output.into(),
            values: BTreeMap::new(),
            duration,
            making,
            unavailable: None,
        };
        Ok(Medium {
            id: "4".into(),
            name: Some("Barres".into()),
            duration,
            generated: Some(made),
            steadying: Vec::new(),
            nested: None,
            progress: None,
            content: None,
        })
    }

    #[test]
    fn a_generated_medium_takes_its_kind_from_its_generator_output()
    -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(kind(&medium("video_alpha", Making::Ready)?), Kind::Video);
        assert_eq!(kind(&medium("audio", Making::Ready)?), Kind::Audio);
        Ok(())
    }

    #[test]
    fn a_generated_medium_says_its_extension_and_its_progress()
    -> Result<(), Box<dyn std::error::Error>> {
        let making = Making::Generating {
            permille: 420,
            elapsed_ms: 2_000,
        };
        let said = said(&medium("video", making)?);
        assert_eq!(said, "vidéo · 00:00:05.000 · graphes · en cours 42 %");
        Ok(())
    }
}
