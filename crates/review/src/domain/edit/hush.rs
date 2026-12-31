//! Les coupes de « Couper les silences » appliquées (SV-429) : un
//! `extract` par coupe cochée, de la dernière à la première, en un seul
//! lot (SV-403) — une entrée d'historique, qu'un seul Ctrl+Z défait.
//!
//! **`extract`, et non un retrait sur la piste de la voix** : il retire
//! l'intervalle de chaque piste non verrouillée et referme le trou, la
//! vidéo liée comme le son, et ce qui est posé au-dessus reste calé sur
//! la parole. Un lit musical qu'on veut garder entier se verrouille : sa
//! piste ne bouge pas (`timeline/remove/extract.rs`).
//!
//! **De la fin vers le début** : une coupe n'avance que ce qui la suit,
//! et celles d'avant restent là où la proposition les a vues.

use svarog_timeline::TimeRange;

use super::{Edit, Op, Party};
use crate::domain::scene::{ItemId, Scene};

/// Le plus de coupes qu'un lot porte : le plafond de `batch`.
pub const MOST_CUTS: usize = 256;

impl Edit {
    /// Les intervalles `cuts` retirés en un lot, gardé par le clip `clip`
    /// et son groupe tels que la scène les place ; `None` sans coupe, au-delà
    /// de `MOST_CUTS`, ou si le clip ne se prend pas — absent, ou sa
    /// piste ou celle d'un membre verrouillée : `extract` laisserait le
    /// membre en place et décalerait la voix.
    #[must_use]
    pub fn hush(scene: &Scene, clip: &ItemId, cuts: &[TimeRange]) -> Option<Self> {
        if cuts.is_empty() || cuts.len() > MOST_CUTS {
            return None;
        }
        let party = Party::take(scene, clip)?;
        let mut cuts = cuts.to_vec();
        cuts.sort_by_key(|cut| std::cmp::Reverse(cut.start()));
        let ops = cuts
            .into_iter()
            .map(|range| Op::Extract { range })
            .collect();
        Some(Self::together(ops, party.guard()))
    }
}
