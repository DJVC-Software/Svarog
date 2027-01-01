//! Le rangement des pages de `timeline_inspect` piste par piste, avant le
//! tri en rangées : un bac par piste du résumé, dans son ordre
//! d'empilement, et un élément qui nomme une piste absente refusé.

use std::collections::HashMap;

use super::item::{Block, Fade, Lane, Pin, TrackId};
use super::page::{Page, Summary};
use super::row::Row;
use super::{SceneError, label};

/// Ce qu'une piste porte, avant d'être trié en rangées.
#[derive(Default)]
struct Bin {
    clips: Vec<Block>,
    layers: Vec<Block>,
    fades: Vec<Fade>,
}

/// Un [`Bin`] par piste du résumé, dans son ordre.
pub(super) struct Bins {
    index: HashMap<TrackId, usize>,
    bins: Vec<Bin>,
}

impl Bins {
    pub(super) fn new(summaries: &[Summary]) -> Self {
        let index = summaries
            .iter()
            .enumerate()
            .map(|(at, summary)| (summary.track_id.clone(), at))
            .collect();
        let bins = summaries.iter().map(|_| Bin::default()).collect();
        Self { index, bins }
    }

    /// Range chaque élément de `page` sur sa piste, et rend ses marqueurs.
    pub(super) fn file(
        &mut self,
        page: Page,
        names: &HashMap<String, String>,
    ) -> Result<Vec<Pin>, SceneError> {
        for clip in page.clips {
            let block = Block {
                id: clip.id,
                span: clip.span,
                label: label(names, clip.media_id.clone()),
                media: Some(clip.media_id),
                link: clip.link,
                source: Some(clip.source),
                speed: Some(clip.speed),
                sound: Some(clip.sound),
                transform: Some(clip.transform),
                color: Some(clip.color),
                title: None,
                motion: Some(clip.motion),
                video_effects: Some(clip.video_effects),
                reverse: clip.reverse,
                freeze: clip.freeze,
                extension_effects: clip.extension_effects,
                stabilization: clip.stabilization,
                enabled: clip.enabled,
            };
            self.bin(&clip.track_id)?.clips.push(block);
        }
        for layer in page.layers {
            self.bin(&layer.track_id)?.layers.push(layer.block);
        }
        for fade in page.transitions {
            self.bin(&fade.track_id)?.fades.push(fade.fade);
        }
        Ok(page.markers)
    }

    fn bin(&mut self, track: &TrackId) -> Result<&mut Bin, SceneError> {
        self.index
            .get(track)
            .and_then(|at| self.bins.get_mut(*at))
            .ok_or_else(|| SceneError::UnknownTrack(track.clone()))
    }

    /// Les rangées, dans l'ordre du résumé dont les bacs sont nés.
    pub(super) fn into_lanes(self, summaries: Vec<Summary>) -> Vec<Lane> {
        summaries
            .into_iter()
            .zip(self.bins)
            .map(|(summary, bin)| Lane {
                track_id: summary.track_id,
                kind: summary.kind,
                name: summary.name,
                muted: summary.muted,
                locked: summary.locked,
                volume: summary.volume,
                solo: summary.solo,
                pan: summary.pan,
                duck: summary.duck,
                guide: summary.guide,
                clips: Row::new(bin.clips),
                layers: Row::new(bin.layers),
                fades: Row::new(bin.fades),
            })
            .collect()
    }
}
