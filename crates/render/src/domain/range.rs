//! La règle de l'intervalle à rendre : pris dans `[0, durée)` de la
//! timeline, et **des deux côtés** sur une frontière de trame.
//!
//! Une écriture, deux lecteurs : [`RenderJob::new`](crate::RenderJob::new)
//! la joue à la construction de la tâche, et
//! [`compile()`](crate::compile()) la rejoue — la fonction est publique et
//! rien ne garantit que son appelant soit passé par le domaine. Sans ce
//! second contrôle, une fenêtre hors timeline ne donnerait aucune pièce,
//! donc un `concat=n=0` que [`FilterGraph::validate`](crate::FilterGraph::validate)
//! laisse passer et que seul le lancement de ffmpeg refuserait.
//!
//! **Les deux bornes sont contraintes, et la fin depuis SV-266
//! seulement.** Chaque branche du graphe est ramenée à zéro
//! (`setpts=PTS-STARTPTS`) puis passée à `fps` avant que `concat` ne les
//! enchaîne : un **début** pris au milieu d'une trame décale tout ce qui
//! suit. Mesuré sur ffmpeg 9.0.1 à 25 i/s, sur une timeline de 10 s
//! rendue en `[2, 4)` : un début à 2,02 s rend 49 trames au lieu de 50 et
//! change 26 empreintes sur 50.
//!
//! Une **fin** hors trame ne décale rien, mais elle allonge : mesuré sur
//! la même timeline, la fenêtre `[2 ; 4,02)` — que SV-081 acceptait —
//! rend **51 trames, 2,040000 s d'image pour 2,020000 s de son**, soit
//! 20 ms d'écart entre les deux flux. La dernière pièce ne vaut alors
//! aucun compte entier de trames, `pin.rs` la laisse passer, et la
//! divergence image/son que ce ticket ferme rentre par là. L'objection —
//! « contraindre la fin refuserait les deux dernières secondes de toute
//! timeline dont la durée n'est pas un multiple de la trame » — est
//! caduque : depuis SV-266 toute borne de clip et de calque tombe sur la
//! trame, donc `Timeline::duration()` aussi, et `[x, durée)` est
//! rendable. Seule une timeline **relue d'un fichier écrit avant
//! SV-266** peut encore en sortir ; son rendu était déjà faux, et le
//! refus le nomme au lieu de le laisser glisser.
//!
//! **À cadence non entière, la règle refuse toute seconde ronde.** À
//! 30000/1001, 24000/1001 ou 60000/1001 i/s, la trame dure `den/num` s
//! et aucun instant en secondes rondes n'en est un multiple : seuls les
//! multiples de `1001/30000 s` sont rendables, et `[2 s, 4 s)` — le
//! critère d'acceptation de SV-081 mot pour mot — est **refusé** sur
//! toute timeline 29,97 / 23,976 / 59,94. C'est pourquoi le refus porte
//! la **trame précédente** ([`Error::RangeOffFrame`]) et pas seulement
//! l'unité : à 29,97, un début demandé à 2 s se répare en 59059/30000 s,
//! que personne ne devine de `1001/30000`.
//!
//! **Ce refus-là est une garde, pas la réparation d'un glissement
//! observé**, et la différence est mesurée. À 25 i/s, un début hors
//! trame décale bel et bien : 2,02 s rend 49 trames au lieu de 50 et
//! change 26 empreintes sur 50. À 29,97 i/s, un début à 2 s rend **0
//! empreinte différente sur 60** — mesuré sur ffmpeg 9.0.1 avec les
//! chaînes qu'écrit le compilateur, sur des sources à 25, 30, 24000/1001
//! et 30000/1001 i/s —, parce que `trim` ramène la fenêtre **et** la
//! découpe de référence à la même trame, si bien que les deux
//! coïncident. Ce que la règle garde ici est donc la promesse « la
//! fenêtre commence exactement où on l'a demandée », non l'image.
//! L'assouplir demanderait de dire à quelle trame un instant hors grille
//! s'arrondit — c'est-à-dire une grammaire d'intervalle, qui appartient
//! au ticket publiant `range` (SV-152, SV-172), pas à celui-ci.

use svarog_timeline::{Error as TimelineError, FrameRate, GridError, TimeRange, Timecode};

use super::error::Error;
use super::overflow::overflow;

/// L'intervalle `range` est-il rendable d'une timeline de `duration`
/// cadencée à `rate` ?
///
/// # Errors
///
/// [`Error::RangeOutsideTimeline`] s'il commence avant zéro ou finit
/// après la durée — sur une timeline vide, tout intervalle est refusé ;
/// [`Error::RangeOffFrame`], portant la borne fautive et la trame
/// précédente, si son début ou sa fin ne tombe pas sur une frontière de
/// trame, le début jugé d'abord ; [`Error::TimeOverflow`] si le numéro de
/// cette trame sort de `i64`.
pub(crate) fn check_range(
    range: TimeRange,
    duration: Timecode,
    rate: FrameRate,
) -> Result<(), Error> {
    // Le dénominateur est positif : le signe du numérateur est celui de
    // l'instant.
    if range.start().num() < 0 || duration < range.end() {
        return Err(Error::RangeOutsideTimeline { range, duration });
    }
    // Le début d'abord : c'est lui qui décale l'image, et un appelant qui
    // se trompe des deux côtés répare la cause avant le symptôme.
    on_frame(range, range.start(), rate)?;
    on_frame(range, range.end(), rate)
}

/// `at`, une borne de `range`, tombe-t-elle sur une trame de `rate` ?
fn on_frame(range: TimeRange, at: Timecode, rate: FrameRate) -> Result<(), Error> {
    match at.frames_at(rate) {
        Ok(_) => Ok(()),
        // `overflow()` panique sur toute variante autre qu'`Overflow` :
        // c'est précisément `Precision` qu'on cherche ici, et le `match`
        // est donc explicite plutôt qu'un `map_err(overflow)`.
        Err(TimelineError::Grid(GridError::Precision { unit, .. })) => {
            Err(off_frame(range, at, unit, rate))
        }
        Err(other) => Err(overflow(other)),
    }
}

/// Le refus d'une borne hors trame, avec celle que l'appelant peut
/// reprendre : le début de la trame qui contient `at`.
fn off_frame(range: TimeRange, at: Timecode, unit: Timecode, rate: FrameRate) -> Error {
    // Les deux lectures ne refusent qu'`Overflow` (`overflow.rs`), et une
    // borne acceptée plus haut tient dans `[0, durée]` : le débordement
    // demanderait une timeline de 2^63 secondes.
    let previous = at
        .frame_containing(rate)
        .and_then(|frame| Timecode::from_frames(frame, rate));
    match previous {
        Ok(previous) => Error::RangeOffFrame {
            range,
            at,
            unit,
            previous,
        },
        Err(other) => overflow(other),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// `[start, end)` en vingt-cinquièmes de seconde.
    fn frames(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
        let range = TimeRange::new(Timecode::new(start, 25)?, Timecode::new(end - start, 25)?)?;
        Ok(range)
    }

    /// Le refus sur une timeline de 10 s cadencée à `rate`, ou
    /// « acceptée ».
    fn verdict_at(range: TimeRange, rate: FrameRate) -> Result<String, Box<dyn StdError>> {
        let duration = Timecode::new(10, 1)?;
        Ok(match check_range(range, duration, rate) {
            Ok(()) => "acceptée".to_owned(),
            Err(refusal) => refusal.to_string(),
        })
    }

    /// Le même verdict, à 25 i/s.
    fn verdict(range: TimeRange) -> Result<String, Box<dyn StdError>> {
        verdict_at(range, FrameRate::FPS_25)
    }

    #[test]
    fn a_window_on_the_frame_grid_and_inside_the_timeline_is_accepted() -> TestResult {
        assert_eq!(verdict(frames(50, 100)?)?, "acceptée");
        assert_eq!(verdict(frames(0, 250)?)?, "acceptée", "la timeline entière");
        Ok(())
    }

    #[test]
    fn a_window_outside_the_timeline_is_refused_with_its_bounds() -> TestResult {
        assert_eq!(
            verdict(frames(50, 300)?)?,
            "intervalle [2/1, 12/1) hors de la timeline de 10/1 s"
        );
        let before = TimeRange::new(Timecode::new(-1, 25)?, Timecode::new(1, 1)?)?;
        assert_eq!(
            verdict(before)?,
            "intervalle [-1/25, 24/25) hors de la timeline de 10/1 s"
        );
        Ok(())
    }

    #[test]
    fn a_window_whose_start_misses_a_frame_is_refused_and_names_the_frame() -> TestResult {
        // 2,02 s : entre la trame 50, à 2,00 s, et la 51, à 2,04 s.
        let off = TimeRange::new(Timecode::new(101, 50)?, Timecode::new(2, 1)?)?;
        assert_eq!(
            verdict(off)?,
            "intervalle [101/50, 201/50) : 101/50 s ne tombe pas sur une trame de 1/25 s ; \
             la trame précédente commence à 2/1 s"
        );
        Ok(())
    }

    #[test]
    fn a_round_second_is_off_the_grid_at_a_fractional_rate() -> TestResult {
        // Le critère d'acceptation de SV-081 mot pour mot, `[2 s, 4 s)`,
        // sur une timeline 29,97 : refusé, parce qu'aucune seconde ronde
        // n'est un multiple de 1001/30000 s. La borne que le refus donne
        // est la trame 59, à 59059/30000 s — et elle, est acceptée.
        let two = Timecode::new(2, 1)?;
        let window = TimeRange::new(two, two)?;
        assert_eq!(
            verdict_at(window, FrameRate::FPS_29_97)?,
            "intervalle [2/1, 4/1) : 2/1 s ne tombe pas sur une trame de 1001/30000 s ; \
             la trame précédente commence à 59059/30000 s"
        );
        // Réparé des **deux** côtés : la durée aussi est un multiple de
        // la trame, sans quoi c'est la fin qui se refuserait.
        let frames = Timecode::from_frames(60, FrameRate::FPS_29_97)?;
        let repaired = TimeRange::new(Timecode::new(59_059, 30_000)?, frames)?;
        assert_eq!(verdict_at(repaired, FrameRate::FPS_29_97)?, "acceptée");
        // La même fenêtre, à 25 i/s, passe : c'est bien la cadence qui
        // refuse, pas l'intervalle.
        assert_eq!(verdict_at(window, FrameRate::FPS_25)?, "acceptée");
        Ok(())
    }

    #[test]
    fn the_bound_the_refusal_names_is_the_frame_before_the_start() -> TestResult {
        // La borne n'est pas l'unité déguisée : elle est plus petite que
        // le début refusé, d'une trame au plus, et elle est sur la grille.
        for (start, den, rate) in [
            (101_i64, 50_u32, FrameRate::FPS_25),
            (2, 1, FrameRate::FPS_29_97),
            (7, 3, FrameRate::FPS_23_976),
        ] {
            let start = Timecode::new(start, den)?;
            let window = TimeRange::new(start, Timecode::new(1, 1)?)?;
            let refused = check_range(window, Timecode::new(10, 1)?, rate);
            let Some(Error::RangeOffFrame { previous, unit, .. }) = refused.err() else {
                return Err(format!("{start:?} à {rate:?} devait être refusé").into());
            };
            assert!(previous < start, "{previous:?} contre {start:?}");
            assert!(
                start.checked_sub(previous)? < unit,
                "plus d'une trame : {previous:?} contre {start:?}"
            );
            assert!(previous.frames_at(rate).is_ok(), "{previous:?} hors grille");
        }
        Ok(())
    }

    #[test]
    fn a_window_whose_end_falls_inside_a_frame_is_refused_and_names_that_end() -> TestResult {
        // La fin à 4,02 s ne décale rien, mais elle allonge : mesuré sur
        // ffmpeg 9.0.1, cette fenêtre rend 51 trames et 2,040000 s
        // d'image pour 2,020000 s de son. Le début, lui, est irréprochable
        // — c'est bien la fin que le refus nomme.
        let end_off = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(101, 50)?)?;
        assert_eq!(
            verdict(end_off)?,
            "intervalle [2/1, 201/50) : 201/50 s ne tombe pas sur une trame de 1/25 s ; \
             la trame précédente commence à 4/1 s"
        );
        Ok(())
    }

    #[test]
    fn the_start_is_judged_before_the_end() -> TestResult {
        // Les deux bornes hors trame : c'est le début qui se dit, parce
        // que c'est lui qui décale l'image.
        let both = TimeRange::new(Timecode::new(101, 50)?, Timecode::new(101, 50)?)?;
        assert_eq!(
            verdict(both)?,
            "intervalle [101/50, 101/25) : 101/50 s ne tombe pas sur une trame de 1/25 s ; \
             la trame précédente commence à 2/1 s"
        );
        Ok(())
    }

    #[test]
    fn the_bounds_are_judged_before_the_frame_grid() -> TestResult {
        // Hors timeline **et** hors trame : c'est la borne qui se dit,
        // celle que l'appelant peut corriger sans connaître la cadence.
        let both = TimeRange::new(Timecode::new(2_001, 100)?, Timecode::new(1, 1)?)?;
        assert_eq!(
            verdict(both)?,
            "intervalle [2001/100, 2101/100) hors de la timeline de 10/1 s"
        );
        Ok(())
    }
}
