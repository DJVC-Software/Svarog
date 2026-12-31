//! Quels calques se posent sur l'image, dans quel ordre, et à quels
//! instants.
//!
//! Les pistes `Text` de la timeline, du bas de la pile vers le haut, et
//! dans chacune les calques par instant de début croissant : le dernier
//! de la liste dessine par-dessus les autres, comme une piste haute
//! recouvre une basse.
//!
//! **Les instants ne sont pas ceux du calque quand on rend une fenêtre.**
//! `drawtext ... enable=gte(t,S)*lt(t,E)` est le seul endroit où le
//! compilateur écrit un instant absolu de timeline, et `t` est le temps
//! du flux **après `concat`**, qui repart de zéro quelle que soit la
//! fenêtre. Un calque laissé à ses instants à lui disparaîtrait donc :
//! mesuré sur ffmpeg 9.0.1, un calque `[0, 2)` rendu dans la fenêtre
//! `[2, 4)` ne se dessine sur aucune des 50 trames, quand il en couvre
//! les 50 une fois rebasé. Chaque calque est donc ramené à l'origine du
//! montage — et celui qu'aucun instant de la fenêtre ne montre ne
//! produit plus de nœud du tout.

use svarog_timeline::{TextLayer, TimeRange, Timeline, Track, TrackKind};

use crate::domain::{Error, overflow};

/// Un calque et les instants où il se dessine **à la sortie**.
pub(in crate::compile) struct Shown<'a> {
    /// Le calque, tel que la timeline le porte.
    pub(in crate::compile) layer: &'a TextLayer,
    /// Quand il est visible dans le flux rendu : ses instants à lui sans
    /// fenêtre, sa part commune avec elle ramenée à zéro sinon.
    pub(in crate::compile) visible: TimeRange,
    /// Ses instants à lui ramenés au flux rendu, bornes hors de la fenêtre
    /// comprises : c'est d'eux que partent son entrée et sa sortie animées
    /// (SV-427).
    pub(in crate::compile) own: TimeRange,
}

/// Les calques de `timeline` que `window` montre, dans l'ordre où ils se
/// posent.
///
/// Une piste muette ne sort rien, ses calques compris — la lecture que
/// `track.rs` fait déjà de ses clips.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si la part commune d'un calque et de la
/// fenêtre, ou son report à l'origine, sort de l'étendue de
/// [`Timecode`](svarog_timeline::Timecode).
pub(in crate::compile) fn layers(
    timeline: &Timeline,
    window: Option<TimeRange>,
) -> Result<Vec<Shown<'_>>, Error> {
    let stacked = timeline
        .tracks()
        .iter()
        .filter(|track| track.kind() == TrackKind::Text && !track.muted)
        .flat_map(Track::layers);
    let mut shown = Vec::new();
    for layer in stacked {
        if let Some(visible) = seen(layer.range, window)? {
            let own = rebased(layer.range, window)?;
            shown.push(Shown {
                layer,
                visible,
                own,
            });
        }
    }
    Ok(shown)
}

/// Les instants de sortie où `range` se dessine ; `None` si la fenêtre
/// ne le montre jamais.
///
/// Sans fenêtre, les siens, sans le moindre calcul : c'est ce qui rend
/// les graphes d'avant ce ticket identiques à l'octet. Avec une fenêtre,
/// la part commune **d'abord**, la soustraction ensuite : dans cet ordre
/// aucun instant négatif ne peut naître, là où `time.rs` écrirait
/// tranquillement un `-0.5` dans le texte du graphe.
fn seen(range: TimeRange, window: Option<TimeRange>) -> Result<Option<TimeRange>, Error> {
    let Some(window) = window else {
        return Ok(Some(range));
    };
    let Some(common) = range.intersection(&window).map_err(overflow)? else {
        return Ok(None);
    };
    let start = common
        .start()
        .checked_sub(window.start())
        .map_err(overflow)?;
    // `overflow()` panique sur toute variante autre qu'`Overflow`, et
    // `TimeRange::new` documente aussi `EmptyRange` : c'est `common`,
    // non vide, qui donne ici la durée, et celle d'un `TimeRange` est
    // strictement positive par construction. L'argument est écrit une
    // fois, en tête de `domain/overflow.rs`, et la propriété plus bas le
    // joue.
    TimeRange::new(start, common.duration())
        .map(Some)
        .map_err(overflow)
}

/// `range` ramené à l'origine de `window` ; tel quel sans fenêtre. Son
/// début peut tomber avant zéro, quand la fenêtre s'ouvre au milieu du
/// calque.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si le report sort de l'étendue de
/// [`Timecode`](svarog_timeline::Timecode).
fn rebased(range: TimeRange, window: Option<TimeRange>) -> Result<TimeRange, Error> {
    let Some(window) = window else {
        return Ok(range);
    };
    let start = range
        .start()
        .checked_sub(window.start())
        .map_err(overflow)?;
    TimeRange::new(start, range.duration()).map_err(overflow)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use proptest::prelude::*;
    use svarog_timeline::{TextStyle, Timecode, fixtures};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// `[start, end)` en secondes entières.
    fn span(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
        let range = TimeRange::new(Timecode::new(start, 1)?, Timecode::new(end - start, 1)?)?;
        Ok(range)
    }

    /// Les textes des calques, dans l'ordre où ils se poseront.
    fn drawn(timeline: &Timeline) -> Result<Vec<&str>, Box<dyn StdError>> {
        Ok(layers(timeline, None)?
            .into_iter()
            .map(|shown| shown.layer.content())
            .collect())
    }

    /// Chaque calque et ses instants de sortie dans `window`, écrits
    /// « texte [start, end) ».
    fn timed(
        timeline: &Timeline,
        window: Option<TimeRange>,
    ) -> Result<Vec<String>, Box<dyn StdError>> {
        Ok(layers(timeline, window)?
            .into_iter()
            .map(|shown| format!("{} {:?}", shown.layer.content(), shown.visible))
            .collect())
    }

    /// Le style du premier calque de `timeline` : ce qui existe déjà,
    /// plutôt qu'un style inventé pour le test.
    fn first_style(timeline: &Timeline) -> Result<TextStyle, Box<dyn StdError>> {
        Ok(layers(timeline, None)?
            .first()
            .ok_or("aucun calque")?
            .layer
            .style
            .clone())
    }

    #[test]
    fn the_layers_come_in_stacking_order_then_by_start() -> TestResult {
        let mut timeline = fixtures::with_text_layers()?;
        assert_eq!(drawn(&timeline)?, ["Titre", "Tiers inférieur"]);
        // Une seconde piste texte se pose par-dessus la première.
        let above = timeline.add_track(TrackKind::Text, "Titres 2")?;
        let id = timeline.fresh()?;
        let layer = TextLayer::new(id, span(0, 1)?, "Au-dessus", first_style(&timeline)?)?;
        timeline.add_layer(above, layer)?;
        assert_eq!(drawn(&timeline)?, ["Titre", "Tiers inférieur", "Au-dessus"]);
        Ok(())
    }

    #[test]
    fn a_muted_text_track_draws_nothing() -> TestResult {
        let mut timeline = fixtures::with_text_layers()?;
        let text = timeline
            .tracks()
            .iter()
            .find(|track| track.kind() == TrackKind::Text)
            .ok_or("aucune piste texte")?
            .id();
        timeline.track_mut(text).ok_or("piste absente")?.muted = true;
        assert!(drawn(&timeline)?.is_empty());
        Ok(())
    }

    #[test]
    fn a_timeline_without_a_text_track_has_no_layer() -> TestResult {
        assert!(drawn(&fixtures::simple_cut()?)?.is_empty());
        Ok(())
    }

    #[test]
    fn without_a_window_a_layer_keeps_its_own_instants() -> TestResult {
        // `with_text_layers` : un titre en [0, 2), un tiers inférieur en
        // [2, 5).
        let timeline = fixtures::with_text_layers()?;
        assert_eq!(
            timed(&timeline, None)?,
            ["Titre [0/1, 2/1)", "Tiers inférieur [2/1, 5/1)"]
        );
        Ok(())
    }

    #[test]
    fn a_layer_is_drawn_at_the_instants_the_window_gives_it() -> TestResult {
        let timeline = fixtures::with_text_layers()?;
        assert_eq!(
            timed(&timeline, Some(span(1, 3)?))?,
            ["Titre [0/1, 1/1)", "Tiers inférieur [1/1, 2/1)"],
            "la fenêtre commence en 1 s : le montage repart de zéro"
        );
        Ok(())
    }

    #[test]
    fn a_layer_outside_the_window_draws_nothing() -> TestResult {
        let timeline = fixtures::with_text_layers()?;
        assert_eq!(
            timed(&timeline, Some(span(3, 5)?))?,
            ["Tiers inférieur [0/1, 2/1)"],
            "le titre de [0, 2) n'est plus là du tout"
        );
        assert_eq!(
            timed(&timeline, Some(span(0, 2)?))?,
            ["Titre [0/1, 2/1)"],
            "un calque adjacent à la fenêtre ne s'y montre pas"
        );
        Ok(())
    }

    #[test]
    fn the_whole_timeline_as_a_window_gives_the_instants_of_no_window() -> TestResult {
        let timeline = fixtures::with_text_layers()?;
        assert_eq!(
            timed(&timeline, Some(span(0, 5)?))?,
            timed(&timeline, None)?
        );
        Ok(())
    }

    proptest! {
        /// Ce que `seen` promet, sur toutes les positions relatives d'un
        /// calque et d'une fenêtre : jamais d'instant négatif, la durée
        /// de la part commune conservée, et **aucune panique** — c'est
        /// ce dernier point que `TimeRange::new` achemine par
        /// `overflow()`, qui panique hors `Overflow` (`domain/overflow.rs`).
        /// Inverser l'ordre — soustraire avant d'intersecter — fait
        /// tomber la première assertion.
        #[test]
        fn a_layer_seen_through_a_window_never_starts_before_zero(
            layer_start in -4..8i64,
            layer_span in 1..=6i64,
            window_start in 0..8i64,
            window_span in 1..=6i64,
        ) {
            let range = TimeRange::new(
                Timecode::new(layer_start, 2)?,
                Timecode::new(layer_span, 2)?,
            )?;
            let window = TimeRange::new(
                Timecode::new(window_start, 2)?,
                Timecode::new(window_span, 2)?,
            )?;
            let common = range.intersection(&window)?;
            match seen(range, Some(window))? {
                None => prop_assert!(common.is_none(), "une part commune non montrée"),
                Some(shown) => {
                    prop_assert!(shown.start().num() >= 0, "{shown:?} commence avant zéro");
                    prop_assert_eq!(
                        Some(shown.duration()),
                        common.map(|common| common.duration())
                    );
                }
            }
        }
    }
}
