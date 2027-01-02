//! Les nœuds d'un fondu, et le découpage des pièces qu'il impose.
//!
//! ```text
//! [v7][v13]xfade=transition=fade:duration=0.5:offset=1.75[v1]
//! [a8][a14]acrossfade=d=0.5[a15]
//! ```
//!
//! **Un fondu ne découpe pas les segments** — `Timeline::segments` ne
//! regarde que les clips —, il découpe les **suites**. Les pièces d'une
//! piste se groupent en suites qu'aucun fondu ne sépare : chacune
//! s'enchaîne par `concat` comme avant ce ticket, et les suites se
//! replient ensuite de gauche à droite, un `xfade` par fondu. Une piste
//! sans fondu est **une seule suite**, donc le `concat=n=K` d'hier.
//!
//! « À l'octet près » depuis SV-075, et ce n'est plus vrai du
//! **graphe** : SV-283 a posé derrière chaque `concat` d'image un nœud
//! qui repose la suite sur la grille (`concat.rs`). Ça l'est encore du
//! **rendu** d'un montage sans pièce d'une trame — mesuré `pts` à `pts`
//! sur cinq montages, à 25/1, 24000/1001 et 30000/1001 : aucune trame
//! déplacée.
//!
//! **Les poignées sont aux extrémités des suites, et là seulement.** La
//! dernière pièce d'une suite porte la queue du fondu qui la ferme, la
//! première de la suivante sa tête : ce sont les deux bouts de matériau
//! que le mélange consomme, et `transitions/handles.rs` les a lus de
//! l'emprise du domaine plutôt que recalculés. Une pièce au milieu d'une suite
//! n'en porte aucune, et c'est ce qui garde une timeline sans fondu
//! identique. Les poignées sont du **temps de piste** : `clip.rs` les
//! ramène dans la source à la vitesse du clip, et un trou (`gap.rs`) ou
//! du silence (`silence.rs`) allonge simplement sa durée, n'ayant pas de
//! source où aller chercher son matériau.
//!
//! **Les deux filtres ne raccourcissent pas de la même façon** — `xfade`
//! rend `offset + b`, `acrossfade` rend `a + b − d` — et ils ne
//! coïncident que si `offset = a − d`. C'est exactement ce que les
//! poignées donnent : mesuré à l'échantillon près, l'image et le son de
//! `fixtures::with_transition()` sortent tous deux à 5,000000 s.
//!
//! **`acrossfade` écrit toujours son `d`.** Sans lui, ffmpeg prend
//! `nb_samples=44100` par défaut, soit 0,919 s à 48 kHz : un fondu audio
//! que personne n'a demandé.
//!
//! Ce module ne décide rien : les durées, les offsets, les moitiés et les
//! refus viennent de `transitions.rs`.

use std::mem::take;

use svarog_timeline::{TimeRange, Timecode};

use crate::domain::Error;
use crate::graph::{AudioLabel, FilterNode, Label, VideoLabel};

use super::time::seconds;
use super::transitions::Fade;
use super::{Builder, overflow};
use xfade::named;

mod xfade;

/// Ce qu'une branche prend d'une pièce : l'intervalle de piste, et les
/// poignées que les fondus voisins lui ajoutent.
#[derive(Debug, Clone, Copy)]
pub(super) struct Part {
    /// Instants de timeline que la pièce couvre.
    pub(super) range: TimeRange,
    /// Matériau à lire avant le début de la pièce, s'il y en a.
    pub(super) head: Option<Timecode>,
    /// Matériau à lire après sa fin, s'il y en a.
    pub(super) tail: Option<Timecode>,
}

impl Part {
    /// La pièce `range` sans poignée : ce que rend une piste sans fondu.
    pub(super) const fn whole(range: TimeRange) -> Self {
        Self {
            range,
            head: None,
            tail: None,
        }
    }

    /// Ce que dure la branche : la pièce et ses poignées.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si la somme sort de l'étendue de
    /// [`Timecode`].
    pub(super) fn duration(self) -> Result<Timecode, Error> {
        let mut duration = self.range.duration();
        for handle in [self.head, self.tail].into_iter().flatten() {
            duration = duration.checked_add(handle).map_err(overflow)?;
        }
        Ok(duration)
    }
}

/// Une suite de pièces qu'aucun fondu ne sépare.
pub(super) struct Run {
    /// Rang de sa première pièce dans la liste des pièces : `audio.rs` y
    /// reprend l'entrée que la branche image de la même pièce a ouverte.
    pub(super) first: usize,
    /// Ses pièces, avec leurs poignées.
    pub(super) parts: Vec<Part>,
}

/// Les pièces groupées en suites, et les poignées que `fades` leur pose.
///
/// Le fondu de rang `k` ferme la suite de rang `k` et ouvre celle de rang
/// `k + 1` : `plan` n'a retenu que des fondus dont la coupe commence une
/// pièce (`transitions.rs`), si bien qu'il y a `fades.len() + 1` suites —
/// une seule, entière, quand il n'y a pas de fondu.
pub(super) fn runs(pieces: &[TimeRange], fades: &[Fade]) -> Vec<Run> {
    let mut runs = Vec::with_capacity(fades.len() + 1);
    let mut cuts = fades.iter().map(|fade| fade.cut).peekable();
    let mut parts = Vec::new();
    let mut first = 0;
    for (rank, &range) in pieces.iter().enumerate() {
        if cuts.next_if(|&cut| cut == range.start()).is_some() {
            runs.push(Run {
                first,
                parts: take(&mut parts),
            });
            first = rank;
        }
        parts.push(Part::whole(range));
    }
    runs.push(Run { first, parts });
    handled(runs, fades)
}

/// Pose la poignée de queue de chaque fondu sur la suite qu'il ferme et
/// sa poignée de tête sur celle qu'il ouvre. Les deux sont égales sous la
/// convention centrée, et ce module ne le suppose nulle part.
fn handled(mut runs: Vec<Run>, fades: &[Fade]) -> Vec<Run> {
    for (rank, fade) in fades.iter().enumerate() {
        if let Some(run) = runs.get_mut(rank)
            && let Some(last) = run.parts.last_mut()
        {
            last.tail = Some(fade.tail);
        }
        if let Some(run) = runs.get_mut(rank + 1)
            && let Some(first) = run.parts.first_mut()
        {
            first.head = Some(fade.head);
        }
    }
    runs
}

impl Builder<'_> {
    /// `[left][right]xfade=…[out]` : le mélange de `fade` entre les deux
    /// suites que `inputs` nomme.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si la durée ou l'offset ne s'écrivent pas
    /// en microsecondes.
    pub(super) fn xfade(
        &mut self,
        fade: &Fade,
        inputs: (VideoLabel, VideoLabel),
        out: VideoLabel,
    ) -> Result<(), Error> {
        let (left, right) = inputs;
        self.graph.nodes.push(FilterNode::new(
            "xfade",
            [
                (
                    "transition",
                    named(&fade.kind, self.assets.effects).to_owned(),
                ),
                ("duration", seconds(fade.duration)?),
                ("offset", seconds(fade.offset)?),
            ],
            [Label::from(left), Label::from(right)],
            [out.into()],
        ));
        Ok(())
    }

    /// `[left][right]acrossfade=d=D[a]` : le même mélange sur le son,
    /// quelle que soit la forme du fondu. Rend l'étiquette neuve qu'il
    /// écrit.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si la durée ne s'écrit pas en
    /// microsecondes.
    pub(super) fn acrossfade(
        &mut self,
        fade: &Fade,
        inputs: (AudioLabel, AudioLabel),
    ) -> Result<AudioLabel, Error> {
        let (left, right) = inputs;
        let out = self.labels.audio();
        self.graph.nodes.push(FilterNode::new(
            "acrossfade",
            [("d", seconds(fade.duration)?)],
            [Label::from(left), Label::from(right)],
            [out.into()],
        ));
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
