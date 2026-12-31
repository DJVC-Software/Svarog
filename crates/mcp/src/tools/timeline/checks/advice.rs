//! Avant de publier (SV-439) : les conseils pour un réseau visé, dans la
//! réponse du contrôle, sous `advice`.
//!
//! **Ce que le domaine ne lit pas, l'adaptateur le lui donne** : les
//! sous-titres, relus du répertoire frère (la première langue qui en a) ;
//! les noms des fichiers des médias, et lesquels sont générés — les voix
//! que `speech_synthesize` range dans `voix/`, à côté du projet, et les
//! médias marqués synthétiques à côté d'eux (`marked.rs`, SV-474) ; les
//! traces d'une autre plateforme dans leurs métadonnées (`traces.rs`) ;
//! l'identité de leur contenu, et les posts publiés depuis Svarog que
//! Diffusion écrit à côté du fichier de prévision (`published.rs`).
//!
//! **Chaque conseil dit sa source** : ici toujours `consensus`, les points
//! sur lesquels les sources de 2026 s'accordent
//! (`docs/analyse/algorithmes-2026.md`). Les constats mesurés sur les
//! posts de l'utilisateur (SV-436) vivent dans la fenêtre, qui ne publie
//! pas ses posts au serveur : c'est elle qui les fait passer devant.

use std::collections::BTreeSet;
use std::path::Path;

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use svarog_project::ProjectService;
use svarog_timeline::{Avoid, Brief, Cue, MediaId, Network, Source, Tip, TrackKind, advise};

use crate::error::{ToolError, text};
use crate::roots::Roots;
use crate::tools::speech::VOICES_DIR;
use crate::tools::time;

use super::{marked, published, traces, zone};

/// Le réseau visé, sous le nom de son préréglage d'export.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
pub(in crate::tools::timeline) enum NetworkParams {
    /// `TikTok`.
    #[serde(rename = "tiktok")]
    Tiktok,
    /// Instagram Reels.
    #[serde(rename = "reels")]
    Reels,
    /// `YouTube` Shorts.
    #[serde(rename = "shorts")]
    Shorts,
    /// Le carré d'un fil.
    #[serde(rename = "square_1080")]
    Square1080,
}

/// Ce que les conseils visent : le réseau, et ce que seul l'auteur sait.
pub(in crate::tools::timeline) struct Aim {
    pub(in crate::tools::timeline) network: Network,
    pub(in crate::tools::timeline) keyword: Option<String>,
    pub(in crate::tools::timeline) caption: Option<String>,
    /// Le créneau prévu, que la prévision prend (SV-480).
    pub(in crate::tools::timeline) slot: Option<super::forecast::Slot>,
}

impl NetworkParams {
    /// Le réseau du domaine.
    pub(in crate::tools::timeline) const fn network(self) -> Network {
        match self {
            Self::Tiktok => Network::TikTok,
            Self::Reels => Network::Reels,
            Self::Shorts => Network::Shorts,
            Self::Square1080 => Network::Square,
        }
    }
}

/// Les conseils pour `aim` sur le projet ouvert de `service`, les textes
/// tenus hors de `avoid`, les médias marqués lus sous `roots`, les posts
/// publiés lus dans le dossier du fichier de prévision `forecasts`.
///
/// # Errors
///
/// `no_project` sans projet ouvert ; `overflow` si une borne de clip sort
/// de l'étendue des instants.
pub(super) fn advice(
    service: &ProjectService,
    aim: &Aim,
    avoid: &[Avoid],
    (roots, forecasts): (&Roots, Option<&Path>),
) -> Result<Vec<Tip>, ToolError> {
    let editor = service.editor()?;
    let cues = cues(service)?;
    let sources = sources(service, roots)?;
    let listed = forecasts.map(|file| file.with_file_name(published::FILE));
    let published = published::published(listed.as_deref(), service.path()?);
    let burnt = zone::burnt(service)?;
    let brief = Brief {
        network: aim.network,
        cues: &cues,
        sources: &sources,
        keyword: aim.keyword.as_deref(),
        caption: aim.caption.as_deref(),
        avoid,
        subtitles: burnt.as_ref().and_then(|(_, track)| zone::band(track)),
        published: published.as_deref(),
    };
    Ok(advise(editor.timeline(), &brief)?)
}

/// Les sous-titres de la première langue qui en a ; aucun si aucun ne se
/// relit, ce que `subtitles_get` dit mieux qu'un conseil.
fn cues(service: &ProjectService) -> Result<Vec<Cue>, ToolError> {
    for language in service.subtitle_languages()? {
        let Ok(Some(srt)) = service.subtitle_srt(language) else {
            continue;
        };
        if let Ok(cues) = svarog_render::srt_cues(&srt)
            && !cues.is_empty()
        {
            return Ok(cues);
        }
    }
    Ok(Vec::new())
}

/// Les médias du projet, une voix de synthèse reconnue à son dossier, un
/// média généré à son marquage (`marked.rs`), la trace d'une plateforme
/// lue dans ses métadonnées — celles des médias à images seulement, que
/// le montage montre (`traces.rs`).
fn sources(service: &ProjectService, roots: &Roots) -> Result<Vec<Source>, ToolError> {
    let project = service.path()?;
    let voices = project.parent().unwrap_or(Path::new("")).join(VOICES_DIR);
    let shown = shown(service)?;
    Ok(service
        .media()
        .list()
        .map(|(media, entry)| Source {
            media,
            name: entry
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            synthesized: entry.path.parent() == Some(voices.as_path())
                || marked::synthetic(&entry.path, roots),
            mark: (shown.contains(&media) && entry.info.video_height().is_some())
                .then(|| traces::mark(&entry.path, roots))
                .flatten(),
            print: Some(published::print(&entry.fingerprint)),
        })
        .collect())
}

/// Les médias que montre un clip actif d'une piste vidéo : seuls ceux-là
/// se lisent pour leurs métadonnées.
fn shown(service: &ProjectService) -> Result<BTreeSet<MediaId>, ToolError> {
    let editor = service.editor()?;
    let tracks = editor.timeline().tracks().iter();
    Ok(tracks
        .filter(|track| track.kind() == TrackKind::Video)
        .flat_map(|track| track.clips().values())
        .filter(|clip| clip.enabled)
        .map(|clip| clip.media)
        .collect())
}

/// Un conseil dans la réponse : son code, son verdict, sa source, sa
/// phrase, l'instant et ce qu'il nomme.
pub(super) fn tip(tip: &Tip) -> Value {
    let mut fields = Map::new();
    fields.insert("code".to_owned(), json!(tip.topic.code()));
    fields.insert("verdict".to_owned(), json!(tip.verdict.code()));
    fields.insert("source".to_owned(), json!("consensus"));
    fields.insert("note".to_owned(), json!(tip.note));
    fields.insert("at".to_owned(), time::compact(tip.at));
    if !tip.clips.is_empty() {
        let ids = tip.clips.iter().map(|id| text(*id)).collect();
        fields.insert("clip_ids".to_owned(), Value::Array(ids));
    }
    if !tip.layers.is_empty() {
        let ids = tip.layers.iter().map(|id| text(*id)).collect();
        fields.insert("layer_ids".to_owned(), Value::Array(ids));
    }
    if !tip.spots.is_empty() {
        let spots = tip.spots.iter().map(zone::suggested).collect();
        fields.insert("suggested".to_owned(), Value::Array(spots));
    }
    Value::Object(fields)
}
