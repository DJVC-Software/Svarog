//! Les répliques que la fenêtre ne dessine pas (SV-479), incrustées dans
//! les morceaux qu'elles touchent.
//!
//! **La fenêtre dessine les sous-titres de la langue lue** depuis le plan
//! du rendu (`review/src/overlay/caption.rs`) ; les morceaux n'en portent
//! aucun. Une réplique qu'elle ne sait pas dessiner — un glyphe que sa
//! police n'a pas, que libass prendrait d'une autre — elle la nomme par
//! son rang : le serveur l'incruste alors, seule, au style de la langue.
//!
//! **Le fichier incrusté ne porte qu'elles**, écrit sous `captions/` du
//! répertoire de lecture, nommé par son empreinte et celle du style. Un
//! morceau qu'une d'elles touche prend cette empreinte dans son nom : il
//! se rend de nouveau quand elles changent, les autres non.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use svarog_project::LanguageTag;
use svarog_render::{Error as RenderError, RenderFile, SubtitleMode, Subtitles, srt_cues};
use svarog_timeline::{TimeRange, Timecode};

use crate::error::{ToolError, ToolFailure};

use super::take::Served;
use super::unwritable;

/// Les répliques que l'image porte : leur fichier, leurs rangs, leurs
/// intervalles et leur empreinte.
#[derive(Debug, Clone)]
pub(super) struct Captions {
    /// La langue, telle que l'appel la nomme.
    pub(super) language: String,
    /// Le fichier des seules répliques servies, au style de la langue.
    pub(super) subtitles: Subtitles,
    /// Leurs rangs dans le fichier de la langue.
    pub(super) cues: Vec<usize>,
    /// Leurs intervalles sur la timeline.
    pub(super) spans: Vec<TimeRange>,
    /// L'empreinte de leur texte et du style.
    pub(super) print: String,
}

impl Captions {
    /// Vrai si une des répliques se montre sur `range`.
    pub(super) fn touch(&self, range: TimeRange) -> bool {
        self.spans
            .iter()
            .any(|span| span.start() < range.end() && range.start() < span.end())
    }
}

/// Les répliques de rangs `cues` des sous-titres `attached` de
/// `language`, écrites sous `dir` ; `None` livrés à côté, ou si aucun rang
/// ne nomme une réplique.
///
/// # Errors
///
/// Le refus du rendu si le `.srt` ne se lit pas, ou si le fichier des
/// répliques ne s'écrit pas.
fn served(
    (language, attached): (&LanguageTag, Subtitles),
    cues: &[usize],
    dir: &Path,
) -> Result<Option<Captions>, ToolFailure> {
    let SubtitleMode::BurnIn { style } = &attached.mode else {
        return Ok(None);
    };
    let srt = fs::read_to_string(&attached.source).map_err(|error| unread(&error))?;
    let all = srt_cues(&srt).map_err(ToolError::from)?;
    let kept: Vec<(usize, &svarog_timeline::Cue)> = all
        .iter()
        .enumerate()
        .filter(|(rank, _)| cues.contains(rank))
        .collect();
    if kept.is_empty() {
        return Ok(None);
    }
    let written = srt_of(kept.iter().map(|(_, cue)| *cue));
    let mut hasher = blake3::Hasher::new();
    hasher.update(written.as_bytes());
    hasher.update(format!("{style:?}").as_bytes());
    let print = hasher.finalize().to_hex()[..32].to_owned();
    let folder = dir.join("captions");
    fs::create_dir_all(&folder).map_err(|error| unwritable(&error))?;
    let source = folder.join(format!("{print}.srt"));
    fs::write(&source, &written).map_err(|error| unwritable(&error))?;
    Ok(Some(Captions {
        language: language.to_string(),
        subtitles: Subtitles {
            source,
            mode: attached.mode.clone(),
        },
        cues: kept.iter().map(|(rank, _)| *rank).collect(),
        spans: kept.iter().map(|(_, cue)| cue.span).collect(),
        print,
    }))
}

/// Les répliques `asked` écrites sous `dir`, s'il y en a à incruster.
pub(super) fn burnt(asked: Option<Served>, dir: &Path) -> Result<Option<Captions>, ToolFailure> {
    let Some((language, attached, cues)) = asked else {
        return Ok(None);
    };
    served((&language, attached), &cues, dir)
}

/// `key`, mêlé de l'empreinte `print` des répliques incrustées s'il y en
/// a : le morceau qui les porte ne se confond pas avec celui sans elles.
pub(super) fn captioned(key: String, print: Option<&str>) -> String {
    let Some(print) = print else {
        return key;
    };
    let mut hasher = blake3::Hasher::new();
    hasher.update(key.as_bytes());
    hasher.update(print.as_bytes());
    hasher.finalize().to_hex()[..32].to_owned()
}

/// Le refus du rendu pour un `.srt` qui ne se lit pas.
fn unread(error: &std::io::Error) -> ToolFailure {
    let refused = RenderError::File {
        file: RenderFile::SubtitleSource,
        kind: error.kind(),
    };
    ToolFailure::from(ToolError::from(refused))
}

/// Les répliques `kept` réécrites en SRT, numérotées de 1.
fn srt_of<'a>(kept: impl Iterator<Item = &'a svarog_timeline::Cue>) -> String {
    let mut written = String::new();
    for (number, cue) in kept.enumerate() {
        let (start, end) = (stamp(cue.span.start()), stamp(cue.span.end()));
        let _ = write!(
            written,
            "{}\n{start} --> {end}\n{}\n\n",
            number + 1,
            cue.text
        );
    }
    written
}

/// `time` en `HH:MM:SS,mmm`, à la milliseconde du dessous.
fn stamp(time: Timecode) -> String {
    let millis = i128::from(time.num()) * 1000 / i128::from(time.den().get());
    let millis = u64::try_from(millis).unwrap_or(0);
    let (seconds, millis) = (millis / 1000, millis % 1000);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_is_written_as_subrip_writes_it() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(stamp(Timecode::new(3_723_045, 1000)?), "01:02:03,045");
        Ok(())
    }
}
