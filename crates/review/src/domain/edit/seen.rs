//! Ce qu'un rognage dit au serveur avoir lu du clip qu'il nomme et des
//! autres membres de son groupe de liens : le `seen` de `timeline_edit`
//! (SV-273, SV-344).
//!
//! Un rognage porte un écart relatif, calculé sur la scène. Le serveur
//! compare ce que `seen` dit au clip et à son groupe tels qu'ils sont, sous
//! le verrou de l'écriture, et refuse en `stale_clip` sans rien écrire si
//! l'un a changé : une écriture de l'agent tombée entre la lecture de la
//! fenêtre et son rognage ne fait plus écrire l'écart sur une borne qu'elle
//! n'a pas vue.
//!
//! **Les quatre valeurs de chaque clip**, recopiées de la scène telles que
//! le serveur les a écrites : la place sur la piste, et la part du média.
//! Un clip que l'agent a glissé dans son média garde sa place, et montre
//! d'autres images à la même borne : la place seule ne le dirait pas.

use svarog_timeline::TimeRange;

use crate::domain::scene::ItemId;

/// Ce qu'un rognage a lu : le clip qu'il nomme, et les autres membres de
/// son groupe de liens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// Le clip rogné.
    pub clip: Times,
    /// Chacun des autres membres de son groupe, nommé par son identifiant,
    /// dans l'ordre des pistes puis par début ; aucun hors groupe. Le
    /// serveur les compare quel que soit leur ordre.
    pub links: Vec<(ItemId, Times)>,
}

/// Les quatre valeurs de temps d'un clip lu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times {
    /// Sa place sur sa piste : `position`, et `duration`, vitesse comprise.
    pub span: TimeRange,
    /// La part de son média qu'il joue : `source.start` et
    /// `source.duration`.
    pub source: TimeRange,
}
