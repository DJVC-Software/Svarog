//! Ce qu'un appel transcrit, lu sous le verrou du projet : les parts de
//! médias, dans l'ordre, et l'audio de chaque média, extrait par le cache.
//!
//! Un clip désactivé ne sort pas au rendu : ses mots ne seraient dits par
//! personne, il est sauté. Un clip lu à l'envers est refusé : ses mots
//! seraient dits à rebours, et aucun temps de mot n'aurait de sens.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::num::{NonZeroU8, NonZeroU32};

use serde_json::json;
use svarog_media::{AudioFormat, AudioSpec};
use svarog_project::ProjectService;
use svarog_timeline::{Clip, Ratio, TimeRange, Timecode};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, ToolFailure, text, tool_error};
use crate::server::SvarogServer;

use super::{Piece, Plan, Scope, Texts, WordsRequest};

/// Ce que whisper lit : 16 kHz, mono, PCM 16 bits.
const WHISPER_RATE: u32 = 16_000;

impl SvarogServer {
    /// Les parts de `request` et l'audio de leurs médias.
    pub(super) fn plan(&self, request: &WordsRequest) -> Result<Plan, ToolFailure> {
        let mut service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let pieces = pieces(&service, &request.scope)?;
        if let Texts::PerClip(texts) = &request.texts
            && texts.len() != pieces.len()
        {
            let message = format!(
                "texts : {} textes pour {} clips, un texte par clip dans leur ordre",
                texts.len(),
                pieces.len()
            );
            return Err(tool_error(INVALID_PARAMS, message)
                .with_details(json!({ "parameter": "texts", "clips": pieces.len() }))
                .into());
        }
        let mut audio = BTreeMap::new();
        for piece in &pieces {
            if let Entry::Vacant(entry) = audio.entry(piece.media) {
                let path = service
                    .media_audio(piece.media, whisper_spec())
                    .map_err(ToolError::from)?;
                entry.insert(path);
            }
        }
        Ok(Plan { pieces, audio })
    }
}

/// Les parts que `scope` désigne, dans l'ordre où elles sont dites.
fn pieces(service: &ProjectService, scope: &Scope) -> Result<Vec<Piece>, ToolError> {
    match scope {
        Scope::Media { id, range } => {
            let whole = TimeRange::new(Timecode::ZERO, service.media().info(*id)?.info.duration)?;
            let source = range.unwrap_or(whole);
            Ok(vec![Piece {
                media: *id,
                source,
                position: source.start(),
                speed: Ratio::new(1, 1)?,
            }])
        }
        Scope::Track(track) => {
            let timeline = service.editor()?.timeline();
            let id = track.resolve(timeline)?;
            let Some(track) = timeline.track(id) else {
                return Err(svarog_timeline::Error::UnknownTrack { track: id }.into());
            };
            track
                .clips()
                .values()
                .filter(|clip| clip.enabled)
                .map(piece)
                .collect()
        }
    }
}

/// La part que `clip` joue.
fn piece(clip: &Clip) -> Result<Piece, ToolError> {
    if clip.reverse {
        return Err(tool_error(
            INVALID_PARAMS,
            format!(
                "clip {} lu à l'envers : ses mots n'ont pas de temps",
                text(clip.id)
            ),
        )
        .with_details(json!({ "clip_id": text(clip.id) })));
    }
    Ok(Piece {
        media: clip.media,
        source: clip.source,
        position: clip.position,
        speed: clip.speed,
    })
}

/// La forme que whisper lit.
fn whisper_spec() -> AudioSpec {
    let rate = NonZeroU32::new(WHISPER_RATE);
    let channels = NonZeroU8::new(1);
    let (Some(sample_rate), Some(channels)) = (rate, channels) else {
        unreachable!("deux constantes non nulles")
    };
    AudioSpec {
        sample_rate,
        channels,
        format: AudioFormat::Wav,
    }
}
