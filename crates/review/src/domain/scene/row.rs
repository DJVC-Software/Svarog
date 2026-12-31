//! Une rangée d'éléments placés dans le temps, lue par fenêtre.
//!
//! Élaguer n'est pas facultatif : la scène garde toute la timeline, et une
//! image qui soumettrait les mille clips de `fixtures::large(1_000)` les
//! paierait tous pour n'en montrer qu'une poignée. La fenêtre se trouve donc
//! par dichotomie, `partition_point`, jamais par un parcours.
//!
//! Piège : trier par début ne suffit pas à trouver le premier élément
//! visible. Tant que les éléments ne se chevauchent pas, les fins sont
//! triées comme les débuts ; mais un projet ouvert malgré ses violations
//! (`svarog_project::load` rend la timeline et la liste de ce qu'elle
//! viole, et le serveur la sert) peut porter un clip long qui en couvre un
//! court. Chercher sur les fins cacherait alors le long dès que la fenêtre
//! dépasse le court. La recherche se fait sur `reach`, le maximum courant
//! des fins, croissant quoi qu'il arrive.

use svarog_timeline::{TimeRange, Timecode};

/// Ce qui occupe un intervalle de temps.
pub trait Spanned {
    /// L'intervalle occupé, `[début, fin)`.
    fn span(&self) -> TimeRange;
}

impl Spanned for TimeRange {
    fn span(&self) -> TimeRange {
        *self
    }
}

/// Des éléments triés par début, et de quoi trouver ceux qu'une fenêtre
/// montre en O(log n).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<T> {
    items: Vec<T>,
    /// `reach[i]` : la plus tardive des fins de `items[..=i]`.
    reach: Vec<Timecode>,
}

impl<T: Spanned> Row<T> {
    /// La rangée de `items`, dans l'ordre de leur début.
    ///
    /// Le tri est stable : deux éléments de même début gardent l'ordre du
    /// serveur.
    pub(super) fn new(mut items: Vec<T>) -> Self {
        items.sort_by_key(|item| item.span().start());
        let mut latest: Option<Timecode> = None;
        let reach = items
            .iter()
            .map(|item| {
                let end = item.span().end();
                let top = latest.map_or(end, |seen| seen.max(end));
                latest = Some(top);
                top
            })
            .collect();
        Self { items, reach }
    }

    /// Tous les éléments, dans l'ordre de leur début.
    #[must_use]
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// Le plus tôt des débuts et le plus tard des fins ; `None` sur une
    /// rangée vide.
    pub(super) fn bounds(&self) -> Option<(Timecode, Timecode)> {
        let first = self.items.first()?.span().start();
        Some((first, *self.reach.last()?))
    }

    /// Les éléments qui partagent au moins un instant avec `window`, dans
    /// l'ordre de leur début.
    ///
    /// Semi-ouvert aux deux bords : un élément qui finit où la fenêtre
    /// commence n'en est pas, un élément qui commence où elle finit non
    /// plus.
    pub fn within(&self, window: TimeRange) -> impl Iterator<Item = &T> {
        let from = self.reach.partition_point(|end| *end <= window.start());
        let to = self
            .items
            .partition_point(|item| item.span().start() < window.end());
        // `from ≤ to` : un élément d'avant `from` finit au plus tard au début
        // de la fenêtre, donc commence avant sa fin. `get` rend une tranche
        // vide plutôt que de paniquer si la preuve venait à tomber.
        let candidates = self.items.get(from..to).unwrap_or_default();
        // Entre les deux bornes, seul un élément couvert par un plus long
        // peut encore tomber hors de la fenêtre.
        candidates
            .iter()
            .filter(move |item| item.span().overlaps(&window))
    }
}
