//! Ce qu'un rendu fait d'un projet dont le cadre n'est pas celui que son
//! préréglage exige (SV-445) : le refuser, ou l'exporter avec des bandes.
//!
//! **Jamais déformé.** Étirer un 16:9 en 9:16 aplatirait chaque visage ;
//! le refus est donc la règle, et les bandes un choix qui se demande. Le
//! refus nomme les deux cadres : celui qui le reçoit sait quoi recadrer.

use serde::{Deserialize, Serialize};

use super::error::Error;
use super::output::RenderOutput;

/// Le sort d'un projet d'un autre cadre que le préréglage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fit {
    /// Refusé ([`Error::FrameMismatch`]) ; par défaut, et la forme d'une
    /// demande écrite avant ce champ.
    #[default]
    Exact,
    /// L'image entière, mise à l'échelle sans déformation dans le cadre
    /// du préréglage, et des bandes noires sur ce qui reste.
    Letterbox,
}

impl Fit {
    /// Vrai pour la valeur par défaut, que la sortie n'écrit pas.
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "`skip_serializing_if` de serde passe le champ par référence"
    )]
    pub(super) const fn is_exact(&self) -> bool {
        matches!(self, Self::Exact)
    }
}

/// Le cadre que `output` exige d'un projet en `resolution`, et qui se
/// refuse.
///
/// # Errors
///
/// [`Error::FrameMismatch`] si le préréglage exige un autre cadre et que
/// la demande ne veut pas de bandes.
pub(super) fn check_frame(output: &RenderOutput, resolution: (u32, u32)) -> Result<(), Error> {
    match output.preset.frame() {
        Some(frame) if frame != resolution && output.fit.is_exact() => {
            Err(Error::FrameMismatch { frame, resolution })
        }
        _ => Ok(()),
    }
}

impl RenderOutput {
    /// Le cadre où mettre l'image d'un projet en `resolution` en bandes,
    /// quand il le faut : la demande en veut, et le préréglage exige un
    /// autre cadre que celui du projet.
    #[must_use]
    pub(crate) fn letterbox(&self, resolution: (u32, u32)) -> Option<(u32, u32)> {
        let frame = self.preset.frame()?;
        (self.fit == Fit::Letterbox && frame != resolution).then_some(frame)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::OutputPreset;
    use super::*;

    fn output(preset: OutputPreset, fit: Fit) -> RenderOutput {
        RenderOutput {
            path: PathBuf::from("final.mp4"),
            preset,
            prefer_hardware: false,
            subtitles: None,
            fit,
        }
    }

    #[test]
    fn a_landscape_project_is_refused_by_a_vertical_preset_with_both_frames() {
        let refused = check_frame(&output(OutputPreset::TikTok, Fit::Exact), (1920, 1080));
        assert_eq!(
            refused.err().map(|error| error.to_string()),
            Some(
                "projet en 1920 × 1080, le préréglage exige 1080 × 1920 : recadrer le projet \
                 à ce cadre, ou exporter avec des bandes"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_project_in_the_frame_of_the_preset_passes_and_needs_no_bands() {
        let tiktok = output(OutputPreset::TikTok, Fit::Letterbox);
        assert!(check_frame(&tiktok, (1080, 1920)).is_ok());
        assert_eq!(tiktok.letterbox((1080, 1920)), None);
    }

    #[test]
    fn bands_asked_for_turn_the_refusal_into_the_frame_of_the_preset() {
        let square = output(OutputPreset::Square1080, Fit::Letterbox);
        assert!(check_frame(&square, (1920, 1080)).is_ok());
        assert_eq!(square.letterbox((1920, 1080)), Some((1080, 1080)));
    }

    #[test]
    fn a_preset_without_a_frame_takes_any_project_and_never_bands_it() {
        let youtube = output(OutputPreset::YouTube1080p, Fit::Letterbox);
        assert!(check_frame(&youtube, (1080, 1920)).is_ok());
        assert_eq!(youtube.letterbox((1080, 1920)), None);
    }
}
