//! Ce qu'un clic a choisi (SV-354) : un clip ou un calque de la scène, une
//! réplique des sous-titres lus, ou la transition d'une coupe (SV-444). Un seul à la fois : l'inspecteur ne
//! montre que lui, et choisir l'un oublie l'autre.
//!
//! **Une réplique se nomme par sa langue et son rang** dans le texte de
//! cette langue : elle n'a pas d'identifiant, et son numéro est lu, pas
//! vérifié. Des sous-titres d'une autre langue, lus depuis, ne la portent
//! pas : l'inspecteur la tait.
//!
//! **Un rang ne vaut que sur le texte où il a été choisi.** Relus dans sa
//! langue, des sous-titres qui ne changent qu'elle — sa correction, un
//! refus qui ne change rien — la gardent. Tout autre changement l'oublie :
//! une réplique que l'agent pose ou retire avant elle ferait nommer à son
//! rang une autre réplique, que l'inspecteur montrerait sans rien dire et
//! qu'une borne retapée corrigerait.

use svarog_timeline::Timecode;

use super::Hand;
use crate::domain::{Cue, ItemId, Subtitles, TrackId};

/// Ce qu'un clic a choisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Chosen {
    /// Un clip ou un calque, par l'identifiant que le serveur lui donne.
    Item(ItemId),
    /// Une réplique.
    Cue {
        /// Les sous-titres où elle a été choisie, ou relus depuis sans
        /// qu'aucune autre réplique n'y change.
        read: Subtitles,
        /// Son rang dans leur texte.
        index: usize,
    },
    /// La transition d'une coupe : elle n'a pas d'identifiant, sa piste et
    /// sa coupe la nomment.
    Transition(TrackId, Timecode),
}

impl Hand {
    /// La réplique choisie : la langue de ses sous-titres, et son rang.
    pub(in crate::window) fn cue(&self) -> Option<(&str, usize)> {
        match &self.selected {
            Some(Chosen::Cue { read, index }) => Some((read.language(), *index)),
            Some(Chosen::Item(_) | Chosen::Transition(..)) | None => None,
        }
    }

    /// La transition choisie : sa piste et sa coupe.
    pub(in crate::window) fn transition(&self) -> Option<(&TrackId, Timecode)> {
        match &self.selected {
            Some(Chosen::Transition(track, at)) => Some((track, *at)),
            Some(Chosen::Item(_) | Chosen::Cue { .. }) | None => None,
        }
    }

    /// Choisit la transition de la coupe `at` de la piste `track`.
    pub(in crate::window) fn choose_transition(&mut self, track: TrackId, at: Timecode) {
        self.selected = Some(Chosen::Transition(track, at));
        self.also.clear();
    }

    /// Choisit la réplique de rang `index` de `read`.
    pub(in crate::window) fn choose_cue(&mut self, read: Subtitles, index: usize) {
        self.selected = Some(Chosen::Cue { read, index });
        self.also.clear();
    }

    /// La réplique choisie, sur `now`, les derniers sous-titres lus : gardée
    /// s'ils ne changent qu'elle, oubliée si une autre y change.
    pub(in crate::window) fn recue(&mut self, now: Option<&Subtitles>) {
        let (Some(Chosen::Cue { read, index }), Some(now)) = (&mut self.selected, now) else {
            return;
        };
        if now.language() != read.language() || now == read {
            return;
        }
        if alone(read.cues(), now.cues(), *index) {
            read.clone_from(now);
        } else {
            self.selected = None;
        }
    }
}

/// Vrai si `now` porte autant de répliques que `read`, chacune, hors celle
/// de rang `index`, au même numéro, au même intervalle et au même texte.
fn alone(read: &[Cue], now: &[Cue], index: usize) -> bool {
    let same =
        |was: &Cue, is: &Cue| was.number == is.number && was.span == is.span && was.text == is.text;
    read.len() == now.len()
        && read
            .iter()
            .zip(now)
            .enumerate()
            .all(|(at, (was, is))| at == index || same(was, is))
}
