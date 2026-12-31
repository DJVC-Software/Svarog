//! Ce qu'un post récolte, et ce que plusieurs posts récoltent ensemble
//! (SV-370), repris de l'accueil du site.
//!
//! Les réseaux ne remontent pas les mêmes compteurs : les vues prennent la
//! mesure la plus proche d'une vue, les réactions les « j'aime » quand le
//! réseau n'a pas mieux. Les pourcentages que Buffer calcule ne
//! s'additionnent pas : seuls les compteurs entrent ici.

use serde::{Deserialize, Serialize};

/// Des compteurs qui s'additionnent, d'un post à l'autre et d'un compte à
/// l'autre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Harvest {
    pub posts: u32,
    pub views: f64,
    pub reactions: f64,
    pub comments: f64,
    pub shares: f64,
    pub saves: f64,
}

impl Harvest {
    /// Un post, d'après ses compteurs nommés comme Buffer les nomme.
    pub(crate) fn of_post(counts: &[(String, f64)]) -> Self {
        let count = |name: &str| {
            counts
                .iter()
                .find(|(named, _)| named == name)
                .map_or(0.0, |(_, value)| *value)
        };
        Self {
            posts: 1,
            views: first(&[count("views"), count("impressions"), count("reach")]),
            reactions: first(&[count("reactions"), count("likes")]),
            comments: count("comments"),
            shares: count("shares") + count("reposts"),
            saves: count("saves"),
        }
    }

    /// Ajoute `other`.
    pub(crate) fn add(&mut self, other: &Self) {
        self.posts += other.posts;
        self.views += other.views;
        self.reactions += other.reactions;
        self.comments += other.comments;
        self.shares += other.shares;
        self.saves += other.saves;
    }

    /// Les vues par post : un compte qui publie beaucoup n'est pas
    /// récompensé de son seul volume.
    pub(crate) fn views_per_post(&self) -> f64 {
        if self.posts == 0 {
            0.0
        } else {
            self.views / f64::from(self.posts)
        }
    }

    /// La part des vues qui a réagi, en pourcentage.
    pub(crate) fn engagement(&self) -> f64 {
        if self.views <= 0.0 {
            0.0
        } else {
            (self.reactions + self.comments + self.shares + self.saves) / self.views * 100.0
        }
    }
}

/// La première valeur non nulle, ou zéro.
fn first(values: &[f64]) -> f64 {
    values
        .iter()
        .copied()
        .find(|value| *value > 0.0)
        .unwrap_or(0.0)
}
