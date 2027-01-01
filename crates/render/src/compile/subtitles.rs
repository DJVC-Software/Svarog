//! Les sous-titres incrustés : le filtre `subtitles` de ffmpeg posé sur
//! l'image entière, après l'enchaînement des branches.
//!
//! ```text
//! [v12]subtitles=filename=/tmp/sr.ass[v1]
//! ```
//!
//! Après `concat`, jamais avant : le texte se pose sur la timeline
//! montée, à ses instants à elle, et non sur un clip dont les instants
//! ont été ramenés à zéro. Une seule passe pour tout le rendu.
//!
//! Le filtre reçoit un script ASS — c'est
//! [`srt_to_ass`](crate::srt_to_ass) qui le tire du `.srt` de la demande
//! et lui donne son style —, et son chemin est le seul lien entre le
//! graphe et le disque : écrire le fichier revient à l'adaptateur
//! (SV-079), le compilateur reste du code pur.
//!
//! Le chemin passe par les deux niveaux d'échappement du graphe
//! (`graph/escape.rs`), comme toute valeur d'option, et cela suffit sous
//! Windows — mesuré sur ffmpeg 9 : `C:\…\sr.ass` écrit tel quel est
//! refusé (« No option name near … »), le `:` du lecteur fermant la
//! valeur et les `\` mangeant les séparateurs ; écrit
//! `C\\:\\\\…\\\\sr.ass`, le filtre ouvre bien le fichier, espaces,
//! apostrophes, virgules et crochets du chemin compris.
//!
//! Le filtre reçoit aussi `fontsdir`, le dossier des polices du script
//! ([`caption_fonts`]) : le sous-titre est dessiné dans le fichier même
//! que le calque texte ouvre par `fontfile=`, pas dans celui que libass
//! trouverait seul (SV-520).

use std::path::{Path, PathBuf};

use svarog_timeline::Timecode;

use crate::domain::Error;
use crate::graph::{FilterNode, VideoLabel};

use super::Builder;
use super::time::seconds;

impl Builder<'_> {
    /// Incruste le script `ass` sur `video`, vers la sortie vidéo du
    /// graphe ; sur une fenêtre qui commence à `origin` (SV-479), l'image
    /// recalée sur les instants de la timeline le temps du filtre, puis
    /// rendue aux siens : le script garde ses horodatages absolus.
    ///
    /// # Errors
    ///
    /// [`Error::SubtitlePathNotUtf8`] si le chemin du script ne s'écrit
    /// pas dans le texte du graphe ; [`Error::TimeOverflow`] si `origin`
    /// ne s'écrit pas en microsecondes.
    pub(super) fn burn_in(
        &mut self,
        video: VideoLabel,
        ass: &Path,
        origin: Timecode,
    ) -> Result<(), Error> {
        let out = self.graph.outputs.0;
        if origin.num() == 0 {
            self.graph.nodes.push(burnt(ass, video, out)?);
            return Ok(());
        }
        let (shifted, burnt_on) = (self.labels.video(), self.labels.video());
        self.graph.nodes.push(rebased(origin, video, shifted)?);
        self.graph.nodes.push(burnt(ass, shifted, burnt_on)?);
        let expr = format!("PTS-round({}/TB)", seconds(origin)?);
        self.graph.nodes.push(FilterNode::new(
            "setpts",
            [("expr", expr)],
            [burnt_on.into()],
            [out.into()],
        ));
        Ok(())
    }
}

/// Le filtre qui incruste le script `ass` sur `from`, vers `to` : le même
/// nœud pour le rendu et pour la trame d'aperçu (SV-455,
/// `ffmpeg/frame/graph.rs`), sans quoi les deux images divergeraient.
///
/// # Errors
///
/// [`Error::SubtitlePathNotUtf8`] si le chemin du script ne s'écrit pas
/// dans le texte du graphe.
pub(crate) fn burnt(ass: &Path, from: VideoLabel, to: VideoLabel) -> Result<FilterNode, Error> {
    let filename = ass.to_str().ok_or(Error::SubtitlePathNotUtf8)?;
    let fonts = caption_fonts(ass);
    let fontsdir = fonts.to_str().ok_or(Error::SubtitlePathNotUtf8)?;
    Ok(FilterNode::new(
        "subtitles",
        [("filename", filename), ("fontsdir", fontsdir)],
        [from.into()],
        [to.into()],
    ))
}

/// Le dossier où libass cherche d'abord les polices du script `ass` :
/// `sous-titres.ass` a les siennes dans `sous-titres.fonts`, qu'y pose
/// [`FontIndex::stage`](crate::FontIndex::stage).
///
/// Sans lui, libass demande la police au système, et le système ne la
/// connaît pas toujours quand l'index la connaît : sous Windows (SV-520),
/// Liberation Sans déclarée pour la session dans le registre est lue par
/// l'index et ignorée de libass, qui se rabat sur Arial — des capitales de
/// 72 px pour les 68 du calque au même corps. Un dossier absent ne gêne
/// pas libass, qui retourne alors au système.
pub(crate) fn caption_fonts(ass: &Path) -> PathBuf {
    ass.with_extension("fonts")
}

/// Le nœud qui rend à une trame de fenêtre l'horodatage qu'elle porte
/// dans le rendu entier : la fenêtre commence à `origin` sur la timeline,
/// mais à zéro dans son graphe (`window.rs`).
///
/// Le filtre `subtitles` choisit la réplique, et l'avancée du surlignage
/// karaoké, d'après l'horodatage de la trame, tronqué à la milliseconde.
/// Sans ce décalage, une trame d'aperçu montrerait la réplique de
/// l'instant `t − origin`.
///
/// `round` n'est pas décoratif : `setpts` tronque son résultat, et
/// `8.04/TB` vaut 8039999,999… en flottant dans la base d'un millionième
/// où `concat` écrit, soit une microseconde de moins que l'horodatage du
/// rendu entier. Arrondi, le décalage est exact dès que `origin` tombe sur la
/// microseconde — toute trame d'une cadence entière.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si `origin` ne s'écrit pas en microsecondes.
pub(crate) fn rebased(
    origin: Timecode,
    from: VideoLabel,
    to: VideoLabel,
) -> Result<FilterNode, Error> {
    let expr = format!("PTS+round({}/TB)", seconds(origin)?);
    Ok(FilterNode::new(
        "setpts",
        [("expr", expr)],
        [from.into()],
        [to.into()],
    ))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::ffi::OsString;
    use std::num::NonZeroU32;
    use std::path::PathBuf;

    use svarog_media::MediaIndex;
    use svarog_timeline::{FrameRate, TimelineSettings};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Le texte du graphe après incrustation de `ass` sur une étiquette
    /// neuve.
    fn written(ass: &Path) -> Result<String, Box<dyn StdError>> {
        written_from(ass, Timecode::ZERO)
    }

    /// [`written`], la fenêtre rendue commençant à `origin`.
    fn written_from(ass: &Path, origin: Timecode) -> Result<String, Box<dyn StdError>> {
        let settings = TimelineSettings::new(
            NonZeroU32::new(48_000).ok_or("base nulle")?,
            FrameRate::FPS_25,
            (640, 360),
        )?;
        let media = MediaIndex::default();
        let fonts = crate::fonts::FontIndex::default();
        let assets = crate::Assets {
            media: &media,
            fonts: &fonts,
            effects: crate::EffectBook::none(),
        };
        let mut builder = Builder::new(settings, assets);
        let joined = builder.labels.video();
        builder.burn_in(joined, ass, origin)?;
        Ok(builder.graph.to_string())
    }

    #[test]
    fn a_window_reads_the_script_at_the_timeline_instants_and_keeps_its_own() -> TestResult {
        assert_eq!(
            written_from(Path::new("sr.ass"), Timecode::new(2, 1)?)?,
            "[v2]setpts=expr=PTS+round(2/TB)[v3];\
             [v3]subtitles=filename=sr.ass:fontsdir=sr.fonts[v4];\
             [v4]setpts=expr=PTS-round(2/TB)[v1]"
        );
        Ok(())
    }

    #[test]
    fn the_filter_reads_the_given_label_and_writes_the_video_output() -> TestResult {
        assert_eq!(
            written(Path::new("sous-titres/sr.ass"))?,
            "[v2]subtitles=filename=sous-titres/sr.ass:fontsdir=sous-titres/sr.fonts[v1]"
        );
        Ok(())
    }

    #[test]
    fn a_windows_path_keeps_its_drive_and_its_separators_through_both_levels() -> TestResult {
        // Mesuré sur ffmpeg 9 : c'est cette forme-là que le filtre ouvre,
        // quand le chemin écrit tel quel est refusé — le `:` fermant la
        // valeur de l'option et les `\` mangeant les séparateurs.
        assert_eq!(
            written(Path::new(r"C:\Films\sr.ass"))?,
            r"[v2]subtitles=filename=C\\:\\\\Films\\\\sr.ass:fontsdir=C\\:\\\\Films\\\\sr.fonts[v1]"
        );
        Ok(())
    }

    #[test]
    fn a_path_with_a_space_a_quote_a_comma_and_brackets_is_protected() -> TestResult {
        assert_eq!(
            written(Path::new(r"C:\Films\d'été, [1]\sr.ass"))?,
            concat!(
                r"[v2]subtitles=filename=C\\:\\\\Films\\\\d\\\'été\, \[1\]\\\\sr.ass",
                r":fontsdir=C\\:\\\\Films\\\\d\\\'été\, \[1\]\\\\sr.fonts[v1]"
            )
        );
        Ok(())
    }

    /// Un chemin que l'UTF-8 n'écrit pas : un demi-substitut isolé sous
    /// Windows, un octet hors UTF-8 ailleurs.
    #[cfg(windows)]
    fn not_utf8() -> PathBuf {
        use std::os::windows::ffi::OsStringExt;

        PathBuf::from(OsString::from_wide(&[0xD800]))
    }

    #[cfg(not(windows))]
    fn not_utf8() -> PathBuf {
        use std::os::unix::ffi::OsStringExt;

        PathBuf::from(OsString::from_vec(vec![0xFF]))
    }

    #[test]
    fn a_path_that_does_not_write_in_utf8_is_refused() {
        let path = not_utf8();
        assert!(path.to_str().is_none(), "{path:?}");
        let refused = written(&path).map_err(|error| error.to_string());
        assert_eq!(
            refused,
            Err("chemin du script de sous-titres : pas de l'UTF-8".to_owned())
        );
    }
}
