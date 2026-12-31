//! Ce que la montée d'un montage relu tient en main, et ce qu'elle monte d'une
//! piste et d'un marqueur.
//!
//! Trois choses traversent tout l'import et n'appartiennent à aucune passe : le
//! générateur d'identifiants (`ids.rs`), le port des médias avec ce qu'il a
//! déjà résolu (`media.rs`), et le rapport de ce qui n'est pas porté
//! (`dropped.rs`). Elles vivent ensemble ici : les passer séparément à chaque
//! lecture ferait quatre paramètres de plus à chacune, et deux exemplaires du
//! générateur serviraient les mêmes identifiants.
//!
//! **Les trois sont `pub(super)` et mutables depuis toute la lecture** : c'est de
//! l'encapsulation par convention, et c'est le prix de la limite de quatre
//! paramètres. Un **quatrième** champ doit donc être une décision et non un
//! réflexe : ce qui n'est pas exigé par plus d'une passe se passe en argument.
//!
//! Une piste monte ses enfants **dans l'ordre de la suite du fichier**, et
//! chacun devient un clip, un calque ou rien (`clip.rs`). Ce qu'OTIO ne porte
//! pas d'une piste — le verrou, la nature svarog, l'identifiant — vient de sa
//! métadonnée ; sans elle, le verrou est ouvert, la nature est celle qu'OTIO
//! déclare et l'identifiant vient du générateur.

use std::collections::BTreeMap;

use svarog_timeline::TrackKind;

use super::clip::{self, Kept};
use super::dropped::Dropped;
use super::ids::{self, Ids};
use super::marker::Marked;
use super::media::Medias;
use super::stored::{StoredMarker, StoredTrack};
use super::track::Laid;
use crate::error::Error;

/// Ce que la montée d'un import tient : le générateur, les médias, et ce
/// qu'elle laisse.
pub(super) struct Mount<'a> {
    /// Le générateur, repris au-delà de ce que le document nomme.
    pub(super) ids: Ids,
    /// Le port des médias, et ce que chaque URL a déjà donné.
    pub(super) medias: Medias<'a>,
    /// Ce que le fichier portait et que le montage ne porte pas, dans l'ordre
    /// où la lecture le rencontre.
    pub(super) dropped: Vec<Dropped>,
}

impl<'a> Mount<'a> {
    /// La montée sur `ids` et `medias`, sans rien de laissé encore.
    pub(super) fn new(ids: Ids, medias: Medias<'a>) -> Self {
        Self {
            ids,
            medias,
            dropped: Vec::new(),
        }
    }

    /// La piste `laid`, ses clips et ses calques montés.
    ///
    /// # Errors
    ///
    /// [`Error::Json`] si un identifiant ne s'écrit pas ; celles de
    /// [`clip::kept`] pour chacun de ses enfants.
    pub(super) fn track(&mut self, laid: &Laid<'_>) -> Result<StoredTrack, Error> {
        let id = ids::identifier(laid.meta.map(|meta| meta.id), &mut self.ids)?;
        let kind = self.kind(laid);
        let mut clips = Vec::new();
        let mut layers = Vec::new();
        for placed in &laid.clips {
            match clip::kept(placed, self)? {
                Kept::Clip(clip) => clips.push(*clip),
                Kept::Layer(layer) => layers.push(*layer),
                Kept::Nothing => (),
            }
        }
        Ok(StoredTrack {
            id,
            kind,
            name: laid.name.clone(),
            muted: laid.muted,
            locked: laid.meta.is_some_and(|meta| meta.locked),
            volume: laid.meta.map(|meta| meta.volume).unwrap_or_default(),
            solo: laid.meta.is_some_and(|meta| meta.solo),
            pan: laid.meta.map(|meta| meta.pan).unwrap_or_default(),
            duck: laid.meta.and_then(|meta| meta.duck),
            clips,
            // Vide : `root.rs` les pose après, par le domaine (`fade.rs`).
            transitions: BTreeMap::new(),
            layers,
        })
    }

    /// Le marqueur `marked`, son identifiant repris ou neuf.
    ///
    /// # Errors
    ///
    /// [`Error::Json`] si son identifiant ne s'écrit pas.
    pub(super) fn marker(&mut self, marked: Marked) -> Result<StoredMarker, Error> {
        Ok(StoredMarker {
            id: ids::identifier(marked.id, &mut self.ids)?,
            at: marked.at,
            label: marked.label,
            color: marked.color,
            note: marked.note,
        })
    }

    /// La nature de la piste : celle que sa métadonnée porte, sinon celle
    /// qu'OTIO déclare.
    ///
    /// OTIO n'en connaît que deux, `Video` et `Audio` : un sous-titre et un
    /// titre y sont de l'image (`otio/track.rs`), et la nature svarog ne vit
    /// que dans la métadonnée. Une piste sans métadonnée revient donc vidéo, et
    /// un `kind` qu'aucun des deux noms ne nomme est nommé dans `dropped` —
    /// trancher d'après le nom de la piste y mettrait des calques que le
    /// domaine refuse.
    ///
    /// La métadonnée gouverne sans que l'écart soit nommé : les quatre natures
    /// du montage se projettent sur deux, et `Video` ne dit rien de plus que ce
    /// que la métadonnée a déjà dit.
    fn kind(&mut self, laid: &Laid<'_>) -> TrackKind {
        if let Some(meta) = laid.meta {
            return meta.kind;
        }
        match laid.otio_kind.as_deref() {
            None | Some("Video") => TrackKind::Video,
            Some("Audio") => TrackKind::Audio,
            Some(_) => {
                self.dropped.push(Dropped::field(&laid.place, "kind"));
                TrackKind::Video
            }
        }
    }
}

#[cfg(test)]
mod tests;
