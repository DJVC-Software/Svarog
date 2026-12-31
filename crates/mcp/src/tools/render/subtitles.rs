//! La piste de sous-titres qu'une demande de rendu porte : celle que le
//! projet ouvert attache sous la langue nommée.
//!
//! **Rien n'est écrit ici.** `subtitles_set` a déjà posé le `.srt` dans le
//! répertoire frère du projet, et le rendu reçoit son chemin. C'est tout
//! l'intérêt de ranger l'index dans le projet : un rendu lancé après coup,
//! par cet outil ou par `svarog render`, trouve le fichier là où il est,
//! sans qu'une session ait à le matérialiser au dernier moment.
//!
//! **Deux types de mode, une correspondance.** `svarog-project` ne dépend
//! pas de `svarog-render` — une tranche verticale n'en importe pas une
//! autre —, et c'est donc l'adaptateur qui fait passer l'un dans l'autre,
//! sur le précédent exact de `Preset::domain()` (`params.rs`). Les trois
//! champs du style sont recopiés : c'est le prix de cette indépendance, et
//! le compilateur le rappelle à qui ajoute un champ d'un côté.

use std::path::PathBuf;

use svarog_project::{
    LanguageTag, ProjectService, SubtitleMode as Attached, SubtitleStyle, SubtitleTrack,
};
use svarog_render::{AssStyle, SubtitleMode, Subtitles};

use crate::error::ToolError;
use crate::tools::subtitles::unknown_subtitles;

/// Les sous-titres que le rendu doit porter pour `language`, tels que le
/// projet ouvert les attache.
///
/// # Errors
///
/// Le refus du service si aucun projet n'est ouvert ; `unknown_subtitles`
/// si le projet ouvert n'attache rien à cette langue — la forme est bonne,
/// c'est l'attache qui manque, et c'est `subtitles_set` qui la pose. Le
/// refus nomme `subtitle_language` : c'est le champ que l'agent a écrit
/// ici, et non celui du même refus rendu par `subtitles_get`.
pub(in crate::tools) fn attached(
    service: &ProjectService,
    language: &LanguageTag,
) -> Result<Subtitles, ToolError> {
    let track = service.subtitles(language).map_err(ToolError::from)?;
    let source = service.subtitle_file(language).map_err(ToolError::from)?;
    // Les deux tiennent de la même présence à l'index : les apparier ici
    // laisse un seul refus, et aucune branche que rien n'atteint.
    let (track, source) = track
        .zip(source)
        .ok_or_else(|| unknown_subtitles(language, "subtitle_language"))?;
    Ok(domain(track, source))
}

/// La demande du domaine du rendu que cette piste-là décrit.
fn domain(track: &SubtitleTrack, source: PathBuf) -> Subtitles {
    let mode = match &track.mode {
        Attached::Sidecar => SubtitleMode::Sidecar,
        Attached::BurnIn { style } => SubtitleMode::BurnIn { style: ass(style) },
    };
    Subtitles { source, mode }
}

/// Le style du script ASS que ce style de projet nomme.
///
/// Le nom de police est recopié tel que l'agent l'a écrit : c'est
/// `srt_to_ass` qui refuse une virgule ou un saut de ligne, lesquels
/// découperaient la ligne `Style:` que libass relit champ par champ.
pub(crate) fn ass(style: &SubtitleStyle) -> AssStyle {
    AssStyle {
        font: style.font.clone(),
        size: style.size,
        margin: style.margin,
        preset: style.preset,
        karaoke: style.karaoke,
        positions: style.positions.clone(),
    }
}
