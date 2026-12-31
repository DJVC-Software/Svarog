//! « Couper les silences » (SV-429) : les silences de la voix d'un clip,
//! demandés au serveur (`media_analyze`, op `silences`, le détecteur de
//! SV-305), puis rendus en coupes que le propriétaire coche ou décoche
//! avant de les appliquer en un seul lot (`proposal.rs`,
//! `edit/hush.rs`).
//!
//! **Une demande du bureau, comme une description** : la détection décode
//! le son du média, une ou deux secondes, et rien d'autre ne part pendant
//! ce temps. Ce qui revient se garde à côté de la scène, en temps du
//! média ; les coupes en temps de piste s'en déduisent à chaque image,
//! sur la scène montrée.
//!
//! **La durée minimale se règle sans redemander** : le serveur rend tout
//! creux d'au moins [`SHORTEST`], et la fenêtre ne garde que ceux qui
//! durent assez. Seul le niveau, choisi avant le clic, part avec la
//! demande.
//!
//! **Une écriture ou une relecture retire la proposition** : elle a été
//! calculée sur une scène qui n'est plus.

mod proposal;
#[cfg(test)]
mod tests;

use svarog_timeline::TimeRange;

use super::desk::Flight;
use super::{Call, Desk, ItemId, Phase, Review};

pub use proposal::{Proposal, Reason, proposals};

/// Le plus court silence que la fenêtre demande au serveur, en secondes
/// (`num`, `den`) : le bas du réglage de la durée minimale.
pub const SHORTEST: (i64, u32) = (3, 10);

/// Les niveaux sous lesquels le son est un silence, en dBFS, que la
/// fenêtre propose : −40 par défaut, le souffle d'un micro ; −50 pour une
/// prise très propre, −30 pour une pièce qui bruisse.
pub const LEVELS: [i16; 3] = [-40, -50, -30];

/// Ce que « Couper les silences » demande : les silences du média du clip
/// sur la part qu'il joue, sous un niveau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hush {
    /// Le clip de la voix.
    pub clip: ItemId,
    /// Son média, tel que `media_list` l'écrit.
    pub media: String,
    /// La part du média qu'il joue.
    pub source: TimeRange,
    /// Le niveau du silence, en dBFS.
    pub level: i16,
}

/// Ce que le serveur a rendu pour un clip : ses silences, en temps du
/// média, triés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hushed {
    /// Le clip demandé.
    pub clip: ItemId,
    /// Les silences de sa source.
    pub silences: Vec<TimeRange>,
}

impl Desk {
    /// Les silences du dernier clip demandé, `None` si aucun ne l'a été
    /// depuis la dernière scène lue.
    #[must_use]
    pub fn hushed(&self) -> Option<&Hushed> {
        self.aside.hushed.as_ref()
    }
}

impl Review {
    /// Fait chercher les silences que `hush` demande : rend
    /// `media_analyze` à envoyer, que la fenêtre tient désormais pour en
    /// vol.
    ///
    /// `None` sans scène montrée, ou tant qu'un appel attend sa réponse :
    /// le propriétaire clique de nouveau une fois l'appel rendu.
    #[must_use]
    pub fn hush(&mut self, hush: Hush) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let call = desk.start(Flight::Hushing).then_some(Call::Hush(hush));
        self.follow.sent(call)
    }
}
