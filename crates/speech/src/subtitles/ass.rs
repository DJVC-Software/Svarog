//! `Advanced SubStation Alpha` : l'en-tête, un style, un `Dialogue` par
//! sous-titre, `H:MM:SS.cc`.
//!
//! C'est le format que le filtre `subtitles` de ffmpeg incruste avec un
//! style (SV-077) ; libass le lit. `WrapStyle: 2` : le lecteur ne replie
//! pas, les lignes sont celles de la découpe, jointes par `\N`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::transcript::Transcript;

use super::{Instant, cues};

/// Style des sous-titres ASS : police, corps, marge.
///
/// Les tailles sont en pixels d'une image de 1920 × 1080 (`PlayResX`,
/// `PlayResY`) ; le lecteur les met à l'échelle de l'image réelle. Le texte
/// est blanc, contouré de noir, centré en bas : ce que le cas d'usage
/// demande.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssStyle {
    /// Famille de police telle que le système la nomme (`DejaVu Sans`) ;
    /// sans virgule : ASS sépare ses champs par des virgules.
    pub font_family: String,
    /// Corps du texte.
    pub size_px: u16,
    /// Distance du texte au bord inférieur de l'image.
    pub margin_bottom_px: u16,
}

impl Transcript {
    /// Sous-titres ASS : les mêmes que [`Transcript::to_srt`], en
    /// `Dialogue` du style `Default` décrit par `style`, les bornes
    /// arrondies au centième de seconde le plus proche, la moitié vers le
    /// haut.
    ///
    /// Les accolades ouvrent un bloc de balises ASS ; rares dans une
    /// transcription, elles sont écrites telles quelles.
    #[must_use]
    pub fn to_ass(&self, style: &AssStyle) -> String {
        Ass(self, style).to_string()
    }
}

/// La transcription et son style, écrits en ASS par `Display`.
struct Ass<'a>(&'a Transcript, &'a AssStyle);

impl fmt::Display for Ass<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        header(f, self.1)?;
        for cue in cues(self.0) {
            writeln!(
                f,
                "Dialogue: 0,{},{},Default,,0,0,0,,{}",
                timestamp(cue.start),
                timestamp(cue.end),
                cue.lines.join("\\N")
            )?;
        }
        Ok(())
    }
}

/// `[Script Info]`, `[V4+ Styles]` avec le seul style `Default`, et la
/// ligne `Format` des événements.
fn header(f: &mut fmt::Formatter<'_>, style: &AssStyle) -> fmt::Result {
    write!(
        f,
        concat!(
            "[Script Info]\n",
            "ScriptType: v4.00+\n",
            "PlayResX: 1920\n",
            "PlayResY: 1080\n",
            "WrapStyle: 2\n",
            "ScaledBorderAndShadow: yes\n",
            "\n",
            "[V4+ Styles]\n",
            "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, ",
            "OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ",
            "ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, ",
            "MarginR, MarginV, Encoding\n",
            "Style: Default,{},{},&H00FFFFFF,&H000000FF,&H00000000,&H80000000,",
            "0,0,0,0,100,100,0,0,1,2,0,2,20,20,{},1\n",
            "\n",
            "[Events]\n",
            "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        ),
        style.font_family, style.size_px, style.margin_bottom_px
    )
}

/// `H:MM:SS.cc`, les heures sur un chiffre au moins.
fn timestamp(at: Instant) -> String {
    let clock = at.clock(100);
    format!(
        "{}:{:02}:{:02}.{:02}",
        clock.hours, clock.minutes, clock.seconds, clock.fraction
    )
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::subtitles::reference::reference;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn style() -> AssStyle {
        AssStyle {
            font_family: "DejaVu Sans".to_owned(),
            size_px: 48,
            margin_bottom_px: 60,
        }
    }

    #[test]
    fn the_reference_ass_is_the_snapshot() -> TestResult {
        insta::assert_snapshot!("reference_ass", reference()?.to_ass(&style()));
        Ok(())
    }

    #[test]
    fn to_ass_writes_the_style_once_and_the_lines_joined_by_a_hard_break() -> TestResult {
        let ass = reference()?.to_ass(&style());
        assert_eq!(ass.matches("\nStyle: Default,DejaVu Sans,48,").count(), 1);
        assert!(
            ass.contains(",20,20,60,1\n"),
            "la marge basse est la dernière marge"
        );
        assert!(
            ass.contains(",Default,,0,0,0,,Prva linija,\\Ndruga linija.\n"),
            "{ass}"
        );
        assert!(
            ass.contains("Dialogue: 0,1:01:01.50,1:01:03.25,Default,"),
            "{ass}"
        );
        Ok(())
    }

    #[test]
    fn json_names_every_field_of_the_style_and_round_trips() -> TestResult {
        let json = serde_json::to_string(&style())?;
        assert_eq!(
            json,
            r#"{"font_family":"DejaVu Sans","size_px":48,"margin_bottom_px":60}"#
        );
        assert_eq!(serde_json::from_str::<AssStyle>(&json)?, style());
        Ok(())
    }
}
