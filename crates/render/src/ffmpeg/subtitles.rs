//! Ce que l'adaptateur fait du `.srt` d'une demande de rendu (SV-077),
//! que le compilateur ne peut pas faire : toucher le disque.
//!
//! Incrustés ([`SubtitleMode::BurnIn`]), le fichier est lu, converti en
//! script ASS au style et à la résolution demandés ([`srt_to_ass`]), et
//! écrit à côté du script de filtres, dans le dossier provisoire du
//! rendu ; c'est son chemin que [`compile`](crate::compile()) reçoit.
//! Livrés ([`SubtitleMode::Sidecar`]), le fichier est copié octet pour
//! octet vers [`RenderOutput::sidecar_path`], et l'image n'est pas
//! touchée.
//!
//! La copie se fait avant le lancement, comme la conversion : un `.srt`
//! introuvable ou illisible refuse le rendu avant ffmpeg, comme le reste
//! des entrées, et ce qui a été écrit s'efface avec la sortie partielle
//! si le rendu échoue ou s'annule (`follow.rs`).
//!
//! Le muxage de la même piste en `mov_text` dans le MP4, que le ticket
//! nomme en option, n'est pas fait : aucun champ de la demande ne le
//! réclame, et [`RenderOutput`] est une forme fermée
//! (`deny_unknown_fields`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::{
    Error, RenderFile, RenderOutput, SubtitleMode, Subtitles, srt_to_ass_measured,
};
use crate::fonts::FontIndex;

use super::file_error;

/// Le script ASS à incruster sur une image de `resolution`, écrit dans
/// `dir`, s'il y en a un ; la police du style mesurée dans `fonts`
/// (SV-478), pour que son corps soit celui d'un calque texte, et ses
/// fichiers posés à côté du script pour libass (SV-520).
///
/// `None` sans sous-titres et en mode [`SubtitleMode::Sidecar`] : l'image
/// ne porte alors rien. Le rendu et la trame d'aperçu (SV-455) passent
/// tous deux par ici : un même `.srt` y devient le même script.
///
/// # Errors
///
/// [`Error::File`] si le `.srt` ne se lit pas ou si le script ne s'écrit
/// pas ; [`Error::Srt`] et [`Error::SubtitleFontName`] de la conversion.
pub(super) fn burn_in(
    subtitles: Option<&Subtitles>,
    resolution: (u32, u32),
    fonts: &FontIndex,
    dir: &Path,
) -> Result<Option<PathBuf>, Error> {
    let Some(subtitles) = subtitles else {
        return Ok(None);
    };
    let SubtitleMode::BurnIn { style } = &subtitles.mode else {
        return Ok(None);
    };
    let source = &subtitles.source;
    let srt = fs::read_to_string(source)
        .map_err(|error| file_error(RenderFile::SubtitleSource, source, &error))?;
    let face = fonts.caption_face(&style.font, &srt);
    let script = srt_to_ass_measured(&srt, style, resolution, &face)?;
    let path = dir.join("subtitles.ass");
    fs::write(&path, script)
        .map_err(|error| file_error(RenderFile::SubtitleScript, &path, &error))?;
    // Le sous-titre se dessine dans le fichier du calque, pas dans la
    // police de repli que libass trouverait seul (SV-520).
    let staged = fonts
        .stage(&style.font, &path)
        .map_err(|error| file_error(RenderFile::SubtitleScript, &path, &error))?;
    tracing::debug!(fonts = %staged.display(), family = %style.font, "polices des sous-titres");
    tracing::debug!(script = %path.display(), source = %source.display(), "sous-titres incrustés");
    Ok(Some(path))
}

/// Copie le `.srt` de la demande à côté de la sortie et rend son chemin,
/// s'il y a des sous-titres à livrer.
///
/// `None` sans sous-titres et en mode [`SubtitleMode::BurnIn`].
///
/// # Errors
///
/// [`Error::File`] si le `.srt` ne se lit pas, ou si la copie ne s'écrit
/// pas — un dossier de sortie absent se dit ici, avant ffmpeg.
pub(super) fn sidecar(output: &RenderOutput) -> Result<Option<PathBuf>, Error> {
    let (Some(path), Some(subtitles)) = (output.sidecar_path(), output.subtitles.as_ref()) else {
        return Ok(None);
    };
    let source = &subtitles.source;
    // Lu puis écrit, plutôt que `fs::copy` : la lecture et l'écriture se
    // nomment alors séparément, et la sortie ne porte ni les droits ni la
    // date du fichier de la demande.
    let bytes =
        fs::read(source).map_err(|error| file_error(RenderFile::SubtitleSource, source, &error))?;
    fs::write(&path, bytes).map_err(|error| file_error(RenderFile::Sidecar, &path, &error))?;
    tracing::debug!(sidecar = %path.display(), source = %source.display(), "sous-titres livrés");
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::io;
    use std::num::NonZeroU32;
    use std::sync::Arc;

    use svarog_media::MediaIndex;
    use svarog_timeline::fixtures;

    use crate::domain::{AssStyle, OutputPreset, RenderJob};

    use super::super::workdir::WorkDir;
    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nЗдраво, свете\n";

    fn style() -> Result<AssStyle, Box<dyn StdError>> {
        Ok(AssStyle {
            positions: Vec::new(),
            font: "DejaVu Sans".to_owned(),
            size: NonZeroU32::new(36).ok_or("taille nulle")?,
            margin: 20,
            preset: None,
            karaoke: None,
        })
    }

    fn output(path: &Path, subtitles: Option<Subtitles>) -> RenderOutput {
        RenderOutput {
            path: path.to_path_buf(),
            preset: OutputPreset::YouTube1080p,
            prefer_hardware: false,
            subtitles,
            fit: crate::Fit::Exact,
        }
    }

    fn job(output: RenderOutput) -> Result<RenderJob, Box<dyn StdError>> {
        let job = RenderJob::new(
            Arc::new(fixtures::simple_cut()?),
            Arc::new(MediaIndex::default()),
            output,
            None,
        )?;
        Ok(job)
    }

    /// Le script que le rendu de `job` incruste, comme `prepare.rs` le
    /// demande.
    fn burnt(job: &RenderJob, dir: &Path) -> Result<Option<PathBuf>, Error> {
        let resolution = job.timeline.settings().resolution();
        burn_in(
            job.output.subtitles.as_ref(),
            resolution,
            &FontIndex::default(),
            dir,
        )
    }

    #[test]
    fn a_burnt_in_srt_becomes_an_ass_script_beside_the_filter_script() -> TestResult {
        let dir = WorkDir::new(crate::domain::RenderId(7_101))?;
        let source = dir.path().join("sr.srt");
        fs::write(&source, SRT)?;
        let subtitles = Subtitles {
            source,
            mode: SubtitleMode::BurnIn { style: style()? },
        };
        let job = job(output(Path::new("final.mp4"), Some(subtitles)))?;
        let script = burnt(&job, dir.path())?.ok_or("aucun script écrit")?;
        assert_eq!(script.parent(), Some(dir.path()));
        let written = fs::read_to_string(&script)?;
        assert!(written.starts_with("[Script Info]"), "{written}");
        assert!(
            written.contains("Здраво, свете"),
            "le cyrillique n'est pas dans le script : {written}"
        );
        // La résolution est celle de la timeline, pas celle de libass.
        assert!(written.contains("PlayResX: 1920"), "{written}");
        Ok(())
    }

    /// La mutation qu'elle tue : le script seul, que libass dessinait dans
    /// sa police de repli quand le système ignorait celle de l'index
    /// (SV-520, Windows).
    #[test]
    fn the_font_of_the_style_is_staged_beside_the_script_for_libass() -> TestResult {
        let dir = WorkDir::new(crate::domain::RenderId(7_104))?;
        let (source, font) = (dir.path().join("sr.srt"), dir.path().join("DejaVuSans.ttf"));
        fs::write(&source, SRT)?;
        fs::write(&font, b"police")?;
        let subtitles = Subtitles {
            source,
            mode: SubtitleMode::BurnIn { style: style()? },
        };
        let job = job(output(Path::new("final.mp4"), Some(subtitles)))?;
        let fonts: FontIndex = [("DejaVu Sans", &font)].into_iter().collect();
        let resolution = job.timeline.settings().resolution();
        let script = burn_in(
            job.output.subtitles.as_ref(),
            resolution,
            &fonts,
            dir.path(),
        )?
        .ok_or("aucun script écrit")?;
        let staged = fs::read(dir.path().join("subtitles.fonts").join("DejaVuSans.ttf"))?;
        assert_eq!(staged, b"police", "{}", script.display());
        Ok(())
    }

    #[test]
    fn a_srt_that_is_not_there_refuses_the_render_before_anything_is_written() -> TestResult {
        let dir = WorkDir::new(crate::domain::RenderId(7_102))?;
        let subtitles = Subtitles {
            source: dir.path().join("absent.srt"),
            mode: SubtitleMode::BurnIn { style: style()? },
        };
        let job = job(output(Path::new("final.mp4"), Some(subtitles)))?;
        let refused = burnt(&job, dir.path());
        assert!(
            matches!(
                refused,
                Err(Error::File {
                    file: RenderFile::SubtitleSource,
                    kind: io::ErrorKind::NotFound,
                })
            ),
            "{refused:?}"
        );
        assert!(
            !dir.path().join("subtitles.ass").exists(),
            "un script a été écrit malgré le refus"
        );
        Ok(())
    }

    #[test]
    fn a_delivered_srt_lands_next_to_the_output_byte_for_byte() -> TestResult {
        let dir = WorkDir::new(crate::domain::RenderId(7_103))?;
        let source = dir.path().join("sr.srt");
        fs::write(&source, SRT)?;
        let subtitles = Subtitles {
            source: source.clone(),
            mode: SubtitleMode::Sidecar,
        };
        let target = dir.path().join("final.mp4");
        let written = sidecar(&output(&target, Some(subtitles)))?.ok_or("aucun sidecar écrit")?;
        assert_eq!(written, dir.path().join("final.srt"));
        assert_eq!(fs::read(&written)?, fs::read(&source)?);
        Ok(())
    }

    #[test]
    fn a_render_without_subtitles_writes_no_script_and_no_sidecar() -> TestResult {
        let dir = WorkDir::new(crate::domain::RenderId(7_104))?;
        let plain = output(&dir.path().join("final.mp4"), None);
        assert_eq!(sidecar(&plain)?, None);
        assert_eq!(burnt(&job(plain)?, dir.path())?, None);
        Ok(())
    }

    #[test]
    fn burnt_in_subtitles_leave_no_sidecar_and_delivered_ones_leave_the_image_alone() -> TestResult
    {
        let dir = WorkDir::new(crate::domain::RenderId(7_105))?;
        let source = dir.path().join("sr.srt");
        fs::write(&source, SRT)?;
        let burnt_in = Subtitles {
            source: source.clone(),
            mode: SubtitleMode::BurnIn { style: style()? },
        };
        let target = dir.path().join("final.mp4");
        assert_eq!(sidecar(&output(&target, Some(burnt_in)))?, None);
        let delivered = Subtitles {
            source,
            mode: SubtitleMode::Sidecar,
        };
        let job = job(output(&target, Some(delivered)))?;
        assert_eq!(burnt(&job, dir.path())?, None);
        Ok(())
    }
}
