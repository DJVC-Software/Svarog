//! Des mots horodatés à la place d'un texte `SubRip` (SV-424) : ce qu'une
//! transcription au mot donne, sans que l'agent ait à écrire le fichier.
//! Ou la piste qui les dit (SV-451) : `{ "from_track": "Voix" }`, et le
//! serveur en trouve les mots lui-même (`tools/words.rs`).
//!
//! Chaque mot devient une réplique `SubRip` à lui seul, à la milliseconde
//! la plus proche : le karaoké lui rend alors son temps exact, et
//! `subtitles_get` relit le fichier qui en est fait. Un mot vide, ou qui ne
//! dure rien, est refusé ici, nommé par son rang : relu par le `SubRip`, il
//! le serait par un numéro de ligne d'un fichier que l'agent n'a pas écrit.

use std::fmt::Write as _;
use std::num::NonZeroU32;

use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::json;
use svarog_speech::Word;
use svarog_timeline::Timecode;

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::time;
use crate::tools::words::ModelParam;

/// Les mots d'une attache : donnés, ou à trouver sur une piste.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(in crate::tools::subtitles) enum WordsParams {
    /// Les mots, chacun avec son intervalle.
    Given(Vec<WordParams>),
    /// La piste qui les dit : le serveur les trouve.
    FromTrack(FromTrackParams),
}

/// Une piste dont les mots deviennent les sous-titres.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::subtitles) struct FromTrackParams {
    /// Le nom exact de la piste de voix : `"Voix"`. Ses clips actifs bout
    /// à bout ; sa langue est celle des sous-titres.
    pub(in crate::tools::subtitles) from_track: String,
    /// Le texte dit, s'il est connu : aligné sur la voix, c'est lui que
    /// les sous-titres écrivent. Absent, la voix est transcrite.
    #[serde(default)]
    pub(in crate::tools::subtitles) text: Option<String>,
    /// Un texte par clip de la piste, dans leur ordre, à la place de
    /// `text`.
    #[serde(default)]
    pub(in crate::tools::subtitles) texts: Option<Vec<String>>,
    /// Le modèle whisper ; `base` par défaut.
    #[serde(default)]
    pub(in crate::tools::subtitles) model: Option<ModelParam>,
}

/// Un mot et l'intervalle où il est dit.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::subtitles) struct WordParams {
    /// Le mot, ponctuation comprise : un point, un point d'exclamation ou
    /// d'interrogation clôt un groupe du karaoké.
    text: String,
    /// Début du mot, `"num/den"` ou `"HH:MM:SS.mmm"`.
    start: String,
    /// Fin du mot, après son début.
    end: String,
}

/// Le texte `SubRip` de `words`, une réplique par mot.
///
/// # Errors
///
/// `invalid_time` sur un instant mal écrit ; `invalid_params` sur un mot
/// vide ou qui finit avant d'avoir commencé, nommant `words[rang]`.
pub(super) fn srt(words: &[WordParams]) -> Result<String, ToolError> {
    let timed = words
        .iter()
        .map(|word| {
            let start = time::read(&word.start, "words")?;
            let end = time::read(&word.end, "words")?;
            Ok((word.text.as_str(), start, end))
        })
        .collect::<Result<Vec<_>, ToolError>>()?;
    cues(&timed)
}

/// Le texte `SubRip` des mots que le serveur a trouvés (SV-451).
///
/// # Errors
///
/// Ceux de [`srt`], qu'un mot du moteur ne devrait pas provoquer.
pub(in crate::tools::subtitles) fn srt_of(words: &[Word]) -> Result<String, ToolError> {
    let timed: Vec<(&str, Timecode, Timecode)> = words
        .iter()
        .map(|word| (word.text.as_str(), word.range.start(), word.range.end()))
        .collect();
    cues(&timed)
}

/// Une réplique par mot, à la milliseconde la plus proche.
fn cues(words: &[(&str, Timecode, Timecode)]) -> Result<String, ToolError> {
    let mut srt = String::new();
    for (rank, &(text, start, end)) in words.iter().enumerate() {
        let start = millis(start)?;
        let end = millis(end)?;
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let field = format!("words[{rank}]");
        if text.is_empty() || end <= start {
            let message = format!("{field} : un mot non vide, qui finit après son début");
            return Err(
                tool_error(INVALID_PARAMS, message).with_details(json!({ "parameter": field }))
            );
        }
        let (start, end) = (stamp(start), stamp(end));
        let _ = write!(srt, "{}\n{start} --> {end}\n{text}\n\n", rank + 1);
    }
    Ok(srt)
}

/// L'instant `time` en millisecondes, au plus proche.
fn millis(time: Timecode) -> Result<u64, ToolError> {
    let thousand = NonZeroU32::new(1_000).unwrap_or(NonZeroU32::MIN);
    let scaled = time.rescale_round(thousand).map_err(|refusal| {
        tool_error(INVALID_PARAMS, format!("words : {refusal}"))
            .with_details(json!({ "parameter": "words" }))
    })?;
    Ok(scaled.num().unsigned_abs())
}

/// `millis` millisecondes en `HH:MM:SS,mmm`.
fn stamp(millis: u64) -> String {
    let (seconds, millis) = (millis / 1_000, millis % 1_000);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: &str, end: &str) -> WordParams {
        WordParams {
            text: text.to_owned(),
            start: start.to_owned(),
            end: end.to_owned(),
        }
    }

    #[test]
    fn each_word_becomes_a_cue_of_its_own_at_the_nearest_millisecond() {
        let words = [
            word("On", "00:00:00.100", "1/4"),
            word("y  va.", "1/4", "48025/48000"),
        ];
        let expected = "1\n00:00:00,100 --> 00:00:00,250\nOn\n\n\
                        2\n00:00:00,250 --> 00:00:01,001\ny va.\n\n";
        assert_eq!(srt(&words).ok().as_deref(), Some(expected));
    }

    #[test]
    fn a_word_ending_before_its_start_is_refused_by_its_rank() {
        let words = [word("On", "0/1", "1/4"), word("va", "1/2", "1/4")];
        let refusal = srt(&words).err().map(|refusal| refusal.to_string());
        assert!(
            refusal
                .as_deref()
                .is_some_and(|text| text.contains("words[1]")),
            "{refusal:?}"
        );
    }
}
