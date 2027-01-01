//! La scène : ce qu'une lecture entière du projet donne à dessiner, gardé
//! pour que la vue le dessine sans rappeler le serveur (SV-242).
//!
//! Pur : ni egui, ni rmcp, ni tokio. L'adaptateur décode chaque réponse en
//! [`Page`] ou en [`MediaPage`] ; [`Scene::assemble`] en fait une scène. Ou
//! il décode la ressource du projet ouvert, qui en donne une d'un seul
//! tenant (`current.rs`) : c'est la lecture du serveur partagé.
//!
//! **Une copie, donc un cache.** La page de `timeline_inspect` est
//! plafonnée à 100 entrées et 64 Kio, et le serveur reconstruit la suite
//! entière à chaque appel, page du milieu comprise : relire à chaque image
//! est exclu. Les pages d'une lecture s'assemblent une fois, et une
//! relecture remplace la scène en entier. Ce module ne décide pas quand
//! relire ; il dit ce qu'une lecture donne.
//!
//! **Une lecture entière, ou rien.** Les pages s'assemblent dans l'ordre
//! de leur lecture, et seulement si chacune annonce une suite sauf la
//! dernière : une lecture interrompue montrerait un projet amputé comme
//! s'il était entier. Il en va de même des pages de `media_list`. Le
//! résumé est celui de la première page, et un élément qui nomme une piste
//! absente de ce résumé est refusé : il n'a nulle part où se dessiner.
//!
//! **L'ordre du serveur pour les pistes, le temps pour le reste.** Les
//! rangées suivent l'ordre d'empilement du résumé, la première en haut ;
//! dans une rangée, les éléments sont triés par début, ce que l'élagage
//! exige (`row.rs`). Les marqueurs n'appartiennent à aucune piste.
//!
//! **Un clip porte le nom de son média** : le nom de fichier que
//! `media_list` rend, sinon l'identifiant du média — un catalogue vide,
//! comme celui de `fixtures::large`, ou un chemin sans nom de fichier.
//!
//! **Ce que la vue peut parcourir n'est pas `[0, durée]`.** La durée que
//! le serveur rend est la fin du dernier clip ou calque, jamais moins que
//! zéro : elle ne compte ni un élément posé avant zéro, que le domaine
//! admet, ni un marqueur posé après la fin. L'étendue de la scène
//! ([`Extent`]) part de zéro et de cette durée, et s'élargit de ce que la
//! scène porte au-delà : bornée à la durée, la vue ne les montrerait
//! jamais.
//!
//! **Le temps reste rationnel.** Rien ici n'est en pixels : la vue place
//! chaque instant au dernier pas, et c'est là seulement qu'un `f64` paraît.
//!
//! **Ce que les poignées doivent savoir vient du serveur** (SV-268) : la
//! cadence du projet, sur laquelle tout relâchement doit tomber ; le
//! verrou de chaque piste ; le groupe de liens de chaque clip, et l'index
//! qui rend les membres d'un groupe (`links.rs`). Comme le résumé, la
//! cadence est celle de la première page.
//!
//! **Ce que l'écran montre du projet vient de la même lecture** (SV-349,
//! `facts.rs`) : la résolution et le rang d'historique de la première
//! page, la durée de chaque média de `media_list`. Rien n'est demandé de
//! plus pour les montrer.

mod bins;
mod current;
mod cuts;
mod facts;
mod generation;
mod inside;
mod item;
mod links;
mod page;
mod placed;
mod row;
mod rows;
mod steadying;
#[cfg(test)]
pub(crate) mod tests;
mod title;

use std::collections::HashMap;

use svarog_timeline::{FrameRate, TimeRange, Timecode};

use super::view::Extent;

pub(crate) use current::Current;
pub use facts::{Facts, Medium, Resolution};
pub use generation::{Generation, Making};
pub use item::{Block, Ducking, Fade, ItemId, Lane, LinkId, Pin, TrackId};
pub use page::{MediaPage, Page};
pub(crate) use page::{Paged, ShapeName};
pub use row::{Row, Spanned};
pub use steadying::{Analysis, Steadying};
pub use title::{Knobs, Title};

use bins::Bins;
use links::Links;
use page::MediaRow;

/// Ce qu'une lecture donne à dessiner : ce que la vue peut parcourir, le
/// projet à côté de ses pistes, les pistes dans l'ordre d'empilement, et
/// les marqueurs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    extent: Extent,
    facts: Facts,
    lanes: Vec<Lane>,
    /// Triés par instant.
    markers: Vec<Pin>,
    /// Les membres de chaque groupe de liens, dans `lanes`.
    links: Links,
}

/// Des pages qui ne font pas une scène.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SceneError {
    /// Aucune page, une dernière page qui annonce une suite, ou une page
    /// d'avant qui n'en annonce pas.
    #[error("lecture inachevée")]
    Incomplete,
    /// Un élément nomme une piste que le résumé ne porte pas.
    #[error("piste {} absente du résumé", .0.0)]
    UnknownTrack(TrackId),
}

impl Scene {
    /// La scène d'une lecture : les pages de `timeline_inspect` et celles
    /// de `media_list`, chacune dans l'ordre de sa lecture.
    ///
    /// # Errors
    ///
    /// [`SceneError::Incomplete`] si l'une des deux lectures n'est pas
    /// entière ; [`SceneError::UnknownTrack`] si un élément nomme une piste
    /// que le résumé de la première page ne porte pas.
    pub fn assemble(pages: Vec<Page>, media: Vec<MediaPage>) -> Result<Self, SceneError> {
        if !complete(&pages) || !complete(&media) {
            return Err(SceneError::Incomplete);
        }
        let Some(first) = pages.first() else {
            return Err(SceneError::Incomplete);
        };
        let summaries = first.tracks.clone();
        let facts = Facts {
            duration: first.duration,
            frame_rate: first.frame_rate,
            resolution: first.resolution,
            media: catalogue(media.into_iter().flat_map(|page| page.media)),
            history: first.rank.history(),
            master: first.master,
        };
        let names = names(&facts.media);
        let mut bins = Bins::new(&summaries);
        let mut markers = Vec::new();
        for page in pages {
            markers.extend(bins.file(page, &names)?);
        }
        let lanes = bins.into_lanes(summaries);
        Ok(Self::of(facts, lanes, markers))
    }

    /// La scène de `lanes`, dans l'ordre d'empilement, et de `markers`,
    /// sur la timeline que `facts` décrit : ce qu'une lecture donne, de
    /// pages ou de la ressource du projet (`current.rs`).
    fn of(facts: Facts, lanes: Vec<Lane>, mut markers: Vec<Pin>) -> Self {
        markers.sort_by_key(|pin| pin.at);
        Self {
            extent: extent(facts.duration, &lanes, &markers),
            facts,
            links: Links::index(&lanes),
            lanes,
            markers,
        }
    }

    /// Du plus tôt au plus tard de ce que la scène porte : de zéro à la
    /// durée de la timeline au moins.
    #[must_use]
    pub const fn extent(&self) -> Extent {
        self.extent
    }

    /// La cadence du projet : toute position, borne ou durée d'un clip est
    /// un multiple de la durée d'une de ses trames.
    #[must_use]
    pub const fn frame_rate(&self) -> FrameRate {
        self.facts.frame_rate
    }

    /// Les pistes, dans l'ordre d'empilement du serveur.
    #[must_use]
    pub fn lanes(&self) -> &[Lane] {
        &self.lanes
    }

    /// Les marqueurs dont l'instant tombe dans `window`, par instant :
    /// celui posé sur le début de la fenêtre en est, celui posé sur sa fin
    /// n'en est pas.
    #[must_use]
    pub fn markers(&self, window: TimeRange) -> &[Pin] {
        let from = self.markers.partition_point(|pin| pin.at < window.start());
        let to = self.markers.partition_point(|pin| pin.at < window.end());
        self.markers.get(from..to).unwrap_or_default()
    }

    /// Tous les marqueurs, par instant : les chapitres les lisent tous
    /// (SV-448).
    #[must_use]
    pub fn pins(&self) -> &[Pin] {
        &self.markers
    }
}

/// Vrai si `pages` est une lecture entière : au moins une page, et
/// chacune annonce une suite sauf la dernière.
fn complete<P: Paged>(pages: &[P]) -> bool {
    pages
        .split_last()
        .is_some_and(|(last, before)| !last.continues() && before.iter().all(Paged::continues))
}

/// Zéro et `duration`, élargis de chaque rangée de `lanes` et des
/// marqueurs, triés par instant.
fn extent(duration: Timecode, lanes: &[Lane], markers: &[Pin]) -> Extent {
    let rows = lanes.iter().flat_map(|lane| {
        [
            lane.clips.bounds(),
            lane.layers.bounds(),
            lane.fades.bounds(),
        ]
    });
    let pins = markers.first().zip(markers.last());
    let pins = pins.map(|(first, last)| (first.at, last.at));
    let least = Extent {
        start: Timecode::ZERO,
        end: duration.max(Timecode::ZERO),
    };
    rows.flatten()
        .chain(pins)
        .fold(least, |extent, (start, end)| Extent {
            start: extent.start.min(start),
            end: extent.end.max(end),
        })
}

/// Les médias de `rows`, dans l'ordre du catalogue.
fn catalogue(rows: impl IntoIterator<Item = MediaRow>) -> Vec<Medium> {
    rows.into_iter()
        .map(|row| {
            // Un média généré se nomme par son générateur : son fichier
            // porte le nom d'une image numérotée, ou aucun (SV-513).
            let made = row.generated.as_ref();
            let title = made.map(|made| made.title.clone().unwrap_or(made.generator.clone()));
            Medium {
                id: row.id,
                name: title.or(row.file_name),
                duration: row.duration,
                generated: row.generated,
                steadying: row.stabilization,
                progress: row.nested.as_ref().and_then(|nesting| nesting.progress),
                content: row
                    .nested
                    .as_ref()
                    .and_then(|nesting| nesting.content.clone()),
                nested: row.nested.map(|nesting| nesting.state),
            }
        })
        .collect()
}

/// Le nom de fichier de chaque média qui en a un.
fn names(media: &[Medium]) -> HashMap<String, String> {
    media
        .iter()
        .filter_map(|medium| Some((medium.id.clone(), medium.name.clone()?)))
        .collect()
}

/// Le libellé d'un clip du média `media` : le nom de fichier que `names`
/// lui donne, sinon son identifiant.
fn label(names: &HashMap<String, String>, media: String) -> String {
    names.get(&media).cloned().unwrap_or(media)
}
