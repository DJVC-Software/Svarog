//! Le chemin d'une lecture (SV-481) : quelle unité du montage — une trame
//! pour l'image, un échantillon pour le son — se lit au rang `k` d'une
//! lecture, en avant ou en arrière, jusqu'au bout ou en boucle entre deux
//! bornes.
//!
//! **Le rang est ce que la lecture a parcouru**, toujours croissant, quel
//! que soit le sens et quelle que soit la boucle : l'horloge du son, les
//! images décodées et l'horizon de l'image se comptent en rangs, et se
//! comparent sans se soucier des tours.
//!
//! **En arrière, la lecture part de l'unité d'avant** : partir de
//! l'instant `t` en reculant lit d'abord ce qui le précède, comme une
//! tête de lecture qu'on tire vers la gauche. La boucle `[lo, hi)` se lit
//! donc de `hi − 1` à `lo` en arrière, de `lo` à `hi − 1` en avant, et le
//! rang qui suit la dernière unité d'un tour est la première du suivant.

/// Le chemin d'une lecture, en unités entières.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    /// L'unité où la lecture part : la première lue en avant, celle qui
    /// suit la première lue en arrière.
    from: i64,
    backward: bool,
    /// La boucle, `[lo, hi)` ; `None`, la lecture va au bout.
    span: Option<(i64, i64)>,
    /// Le montage tient les unités `[0, end)`.
    end: i64,
}

impl Route {
    /// La lecture de `[0, end)` depuis `from`, en arrière si `backward`,
    /// en boucle sur `span` s'il est dans le montage et non vide ; partie
    /// hors de la boucle, elle part de son bord d'entrée.
    #[must_use]
    pub fn new(from: i64, backward: bool, span: Option<(i64, i64)>, end: i64) -> Self {
        let span = span
            .map(|(lo, hi)| (lo.max(0), hi.min(end)))
            .filter(|(lo, hi)| lo < hi);
        let from = from.clamp(0, end);
        let from = match span {
            Some((lo, hi)) if !backward && !(lo..hi).contains(&from) => lo,
            Some((lo, hi)) if backward && !(lo + 1..=hi).contains(&from) => hi,
            _ => from,
        };
        Self {
            from,
            backward,
            span,
            end,
        }
    }

    /// L'unité où la lecture part, la boucle prise en compte.
    #[must_use]
    pub const fn from(&self) -> i64 {
        self.from
    }

    /// L'unité lue au rang `k` ; `None` avant le départ ou au-delà du bout.
    #[must_use]
    pub fn unit(&self, k: i64) -> Option<i64> {
        self.stretch(k).map(|(unit, _)| unit)
    }

    /// L'unité lue au rang `k`, et combien de rangs, elle comprise, se
    /// lisent d'affilée dans le même sens sans tour ni bout ; `None` avant
    /// le départ ou au-delà du bout.
    #[must_use]
    pub fn stretch(&self, k: i64) -> Option<(i64, i64)> {
        if k < 0 {
            return None;
        }
        match (self.backward, self.span) {
            (false, None) => {
                let unit = self.from.checked_add(k)?;
                (unit < self.end).then_some((unit, self.end - unit))
            }
            (true, None) => {
                let unit = self.from.checked_sub(k)?.checked_sub(1)?;
                (unit >= 0).then_some((unit, unit + 1))
            }
            (false, Some((lo, hi))) => {
                let unit = folded(self.from - lo + k, hi - lo) + lo;
                Some((unit, hi - unit))
            }
            (true, Some((lo, hi))) => {
                let unit = hi - 1 - folded(hi - self.from + k, hi - lo);
                Some((unit, unit - lo + 1))
            }
        }
    }

    /// Les rangs que la lecture parcourt avant le bout ; `None` en boucle,
    /// où elle n'en a pas.
    #[must_use]
    pub const fn remaining(&self) -> Option<i64> {
        match (self.span, self.backward) {
            (Some(_), _) => None,
            (None, false) => Some(self.end.saturating_sub(self.from)),
            (None, true) => Some(self.from),
        }
    }
}

/// `offset` ramené dans un tour de `length`.
fn folded(offset: i64, length: i64) -> i64 {
    offset.rem_euclid(length.max(1))
}

#[cfg(test)]
mod tests {
    use super::Route;

    /// Les unités des rangs `0..count`.
    fn units(route: &Route, count: i64) -> Vec<Option<i64>> {
        (0..count).map(|k| route.unit(k)).collect()
    }

    /// Tue : une lecture qui dépasse le bout, ou recule depuis l'unité de
    /// départ au lieu de celle d'avant.
    #[test]
    fn a_reading_goes_to_the_end_forward_and_to_zero_backward() {
        let forward = Route::new(7, false, None, 10);
        assert_eq!(units(&forward, 4), [Some(7), Some(8), Some(9), None]);
        let backward = Route::new(2, true, None, 10);
        assert_eq!(units(&backward, 3), [Some(1), Some(0), None]);
        assert_eq!(
            (forward.remaining(), backward.remaining()),
            (Some(3), Some(2))
        );
    }

    /// LE CRITÈRE de la boucle, au rang près : après la dernière unité
    /// d'un tour vient la première, sans unité sautée ni répétée, dans
    /// les deux sens.
    #[test]
    fn a_loop_comes_back_to_its_first_unit_right_after_its_last() {
        let forward = Route::new(4, false, Some((3, 6)), 10);
        let expected = [4, 5, 3, 4, 5, 3, 4].map(Some);
        assert_eq!(units(&forward, 7), expected);
        let backward = Route::new(5, true, Some((3, 6)), 10);
        assert_eq!(units(&backward, 5), [4, 3, 5, 4, 3].map(Some));
        assert_eq!(forward.remaining(), None);
    }

    /// Tue : une boucle partie hors de ses bornes, qui ne s'y ramène pas.
    #[test]
    fn a_loop_started_outside_starts_at_its_entry_edge() {
        assert_eq!(Route::new(9, false, Some((3, 6)), 10).from(), 3);
        assert_eq!(Route::new(3, true, Some((3, 6)), 10).from(), 6);
        assert_eq!(Route::new(6, true, Some((3, 6)), 10).from(), 6);
    }

    /// Tue : une longueur d'affilée qui passe le tour ou le bout.
    #[test]
    fn a_stretch_stops_at_the_turn_and_at_the_end() {
        let looped = Route::new(4, false, Some((3, 6)), 10);
        assert_eq!(looped.stretch(0), Some((4, 2)));
        assert_eq!(looped.stretch(2), Some((3, 3)));
        let backward = Route::new(5, true, Some((3, 6)), 10);
        assert_eq!(backward.stretch(0), Some((4, 2)));
        assert_eq!(Route::new(0, false, None, 10).stretch(9), Some((9, 1)));
        assert_eq!(Route::new(0, false, None, 10).stretch(-1), None);
    }
}
