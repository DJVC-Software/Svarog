//! La fenêtre à rendre : quelles pièces de la timeline entrent dans le
//! montage, sur quelle durée le son se pose et d'où les instants de
//! la sortie se comptent (SV-081, SV-075).
//!
//! Le ticket dit « prendre les segments qui intersectent l'intervalle et
//! décaler les temps ». La première moitié est ici ; **la seconde est à
//! retourner**. Les pièces restent en temps de timeline, parce que rien
//! de ce qu'une **branche** écrit n'est un instant absolu : `trim` et
//! `atrim` portent des temps de **source**, calculés par une différence
//! (`clip.rs`, `source_bounds`), et `color` comme `anullsrc` portent des
//! **durées**. Retailler une pièce suffit donc à leur donner les bonnes
//! valeurs, sans rien décaler. Et l'origine du montage est toujours
//! zéro : `concat` ramène chaque branche à la suite de la précédente,
//! quelle que soit la fenêtre.
//!
//! Trois instants seulement se décalent, et aucun n'est dans une pièce :
//!
//! - la durée de la sortie audio, quand aucune piste ne sonne
//!   ([`rendered`]) — sans quoi une timeline muette de 10 s rendue en
//!   `[2, 4)` donne un conteneur de 10 s pour 2 s d'image, mesuré ;
//! - les instants de visibilité des calques texte (`text/stack.rs`) ;
//! - l'`offset` d'un `xfade` (SV-075, `transitions.rs`), depuis que des
//!   fondus se montent : un nœud de **jointure** n'est pas une branche,
//!   et l'offset est un instant de la sortie. C'est de
//!   [`rendered`]`.start()` qu'il se compte.
//!
//! Le chevauchement n'est pas réécrit ici : c'est
//! [`TimeRange::intersection`] qui le décide, et c'est elle qui garantit
//! qu'un segment seulement adjacent à la fenêtre ne fabrique pas une
//! pièce vide.
//!
//! **Ce que [`rendered`] promet, et à quelles conditions.** Le son reçoit
//! la durée **exacte** de la fenêtre ; l'image vaut la somme des durées de
//! pièces, une par branche — `color=d=` pour un trou (`gap.rs`), une
//! branche épinglée à son compte de trames pour un clip (`clip.rs`,
//! `pin.rs`) —, que `concat` met bout à bout.
//!
//! **Les deux ne suivent pas le même chemin, et c'est la cause commune de
//! ce qui suit** : l'image est épinglée à un **compte de trames**, le son
//! est coupé à la **microseconde** (`atrim`, `anullsrc=d=`). Ils
//! coïncident exactement tant que chaque pièce vaut un nombre entier de
//! trames **rendues**. C'est le cas dès que la timeline est bâtie par les
//! opérations gardées de SV-266, que la fenêtre a ses deux bornes sur la
//! trame (`domain/range.rs`) et qu'aucune pièce ne vaut moins de **deux**
//! trames. Mesuré sur ffmpeg 9.0.1 : une fenêtre de 2 s faite de quatre
//! trous de deux trames et de quatre morceaux de 13, 10, 11 et 8 trames
//! rend **50 trames, 2,000000 s**, sur des sources à 25, 30, 30000/1001 et
//! 12 i/s, et l'image et le son sortent à la même longueur
//! (`render/tests/frames.rs`).
//!
//! Avant SV-266, la même fenêtre en bornes hors trame — quatre trous de
//! 0,017 s, quatre morceaux de 0,483 s — rendait **53 trames, 2,120000 s**
//! quand `anullsrc=d=` avait reçu `2` : 120 ms d'écart entre les deux
//! flux, et trois trames au-dessus de la tolérance du critère de SV-081.
//! Ces bornes ne se **posent** plus ; une timeline **relue** d'un fichier
//! écrit avant ce ticket les porte encore, et son rendu vaut désormais 56
//! trames — mesuré et épinglé par
//! `a_project_written_before_the_rule_still_renders_fifty_six_frames`,
//! dont l'en-tête dit pourquoi ce chiffre a **monté** avec SV-283.
//!
//! **Ce que le rendu garantit depuis SV-283** : le nombre de trames
//! rendues vaut la somme, sur toutes les branches de la suite, du compte
//! de chaque branche — pour toute pièce d'**une trame ou plus**, à 25
//! i/s comme à 30000/1001.
//!
//! **Un résidu mesuré, hors périmètre**, et la garantie ne le couvre
//! pas :
//!
//! - ~~la pièce qu'une poignée de fondu élargit d'un nombre impair de
//!   demi-trames reste non épinglée (**SV-284**) : mesuré, son compte de
//!   trames sort juste.~~ **Fermé par SV-284, et cette mesure-là était
//!   incomplète** : le compte ne sortait juste que sur une source à la
//!   cadence de la timeline ; ailleurs il dérivait d'une trame.
//!   `transitions/grid.rs` cale désormais l'emprise rendue sur la
//!   trame, et ces pièces sont épinglées comme les autres ;
//! - une timeline relue d'un fichier antérieur à SV-266, dont aucune
//!   borne n'est garantie : la géométrie de `frames/legacy.rs` y rend 56
//!   trames et 2,240000 s d'image pour les 50 trames et 2 s qu'elle
//!   occupe — 53 et 2,120000 s avant SV-283, deux défauts s'y masquant.
//!   **SV-286** le porte, et son critère est que cette géométrie rende
//!   50 trames et 2,000000 s.
//!
//! **Le résidu de la pièce d'une trame est fermé** (SV-283). La prose
//! d'ici disait « `n` pièces d'une trame en perdent `n − 1` » et « la
//! perte croît avec le nombre de pièces » : c'était **faux**, la sortie
//! saturait à 2 quel que soit `n` — 1, 2, 2, 2, 2, 2, 2 mesurées pour
//! `n` = 1, 2, 3, 4, 5, 6, 10. Le « 97 trames pour 104 » de huit paires
//! « trou d'une trame + clip de douze », lui, était juste. Ces montages
//! rendent aujourd'hui leur compte entier ; `compile/concat.rs` dit ce
//! que `concat` calculait mal, et `render/tests/frames/residue.rs` le
//! mesure.

use svarog_timeline::{Segment, TimeRange, Timecode};

use crate::domain::{Error, overflow};

/// Les pièces à monter : les segments eux-mêmes sans fenêtre, sinon la
/// part de chacun que la fenêtre garde, dans le même ordre.
///
/// Sans fenêtre, aucun filtre et aucun calcul : la suite rendue est
/// celle qu'on a reçue, et les graphes d'avant ce ticket ne bougent pas
/// d'un octet.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si la durée d'une part commune sort de
/// l'étendue de [`Timecode`] — deux bornes dans des bases premières
/// entre elles.
pub(super) fn pieces(
    segments: &[Segment],
    window: Option<TimeRange>,
) -> Result<Vec<TimeRange>, Error> {
    let Some(window) = window else {
        return Ok(segments.iter().map(|segment| segment.range).collect());
    };
    let mut pieces = Vec::with_capacity(segments.len());
    for segment in segments {
        let common = segment.range.intersection(&window).map_err(overflow)?;
        pieces.extend(common);
    }
    Ok(pieces)
}

/// L'intervalle rendu : la fenêtre s'il y en a une, sinon `[0, whole)`.
///
/// Sa **durée** est le seul temps absolu du côté son — celle du silence
/// que le graphe rend quand aucune piste ne sonne (`silence.rs`). Son
/// **début** est l'origine dont `transitions.rs` retranche la coupe d'un
/// fondu pour écrire l'`offset` de son `xfade` : sans fenêtre, c'est
/// zéro, et l'offset est la coupe elle-même moins sa demi-durée.
///
/// L'intervalle a un nom pour qu'un test puisse le faire tomber, et il
/// est rendu entier plutôt qu'en durée seule parce que c'est **lui** qui
/// dit si l'emprise d'un fondu tient dans ce qu'on rend : `[0, whole)`
/// est un intervalle comme un autre, et un fondu dont l'emprise
/// déborderait de la timeline s'y refuse de la même façon que sous une
/// fenêtre.
///
/// La durée rendue est **exacte**, et l'image la tient aux conditions que
/// l'en-tête du module énumère : bornes posées par les opérations gardées
/// de SV-266, fenêtre sur la trame des deux côtés (`domain/range.rs`), et
/// aucune pièce sous deux trames.
///
/// # Errors
///
/// [`Error::EmptyTimeline`] si `whole` est nulle ou négative ;
/// [`compile()`](crate::compile()) l'a déjà refusée avant d'arriver ici.
pub(super) fn rendered(window: Option<TimeRange>, whole: Timecode) -> Result<TimeRange, Error> {
    if let Some(window) = window {
        return Ok(window);
    }
    TimeRange::new(Timecode::ZERO, whole).map_err(|_| Error::EmptyTimeline)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use proptest::prelude::*;
    use svarog_timeline::{Timeline, fixtures};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// `[start, end)` en secondes entières.
    fn span(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
        let range = TimeRange::new(Timecode::new(start, 1)?, Timecode::new(end - start, 1)?)?;
        Ok(range)
    }

    /// Les pièces de `timeline` dans `window`, écrites `[start, end)` en
    /// fractions.
    fn cut(
        timeline: &Timeline,
        window: Option<TimeRange>,
    ) -> Result<Vec<String>, Box<dyn StdError>> {
        let segments = timeline.segments()?;
        Ok(pieces(&segments, window)?
            .iter()
            .map(|piece| format!("{piece:?}"))
            .collect())
    }

    #[test]
    fn no_window_gives_back_the_segments_unchanged() -> TestResult {
        // `simple_cut` : deux clips, coupe en 2 s, durée 5 s.
        let timeline = fixtures::simple_cut()?;
        assert_eq!(cut(&timeline, None)?, ["[0/1, 2/1)", "[2/1, 5/1)"]);
        Ok(())
    }

    #[test]
    fn segments_outside_the_window_are_dropped_and_the_others_clipped() -> TestResult {
        let timeline = fixtures::simple_cut()?;
        assert_eq!(
            cut(&timeline, Some(span(1, 3)?))?,
            ["[1/1, 2/1)", "[2/1, 3/1)"],
            "la fenêtre traverse la coupe : deux pièces, taillées des deux côtés"
        );
        assert_eq!(
            cut(&timeline, Some(span(3, 4)?))?,
            ["[3/1, 4/1)"],
            "le premier segment n'est pas touché"
        );
        Ok(())
    }

    #[test]
    fn a_window_that_starts_on_a_cut_drops_the_segment_before_it() -> TestResult {
        // La fenêtre et le segment `[0, 2)` sont adjacents, non
        // chevauchés : `TimeRange::intersection` le dit, et une règle
        // réécrite à la main en `start <= other.end()` ferait ici une
        // troisième pièce, vide.
        let timeline = fixtures::simple_cut()?;
        assert_eq!(cut(&timeline, Some(span(2, 5)?))?, ["[2/1, 5/1)"]);
        Ok(())
    }

    #[test]
    fn the_whole_timeline_as_a_window_gives_back_the_segments() -> TestResult {
        let timeline = fixtures::simple_cut()?;
        assert_eq!(cut(&timeline, Some(span(0, 5)?))?, cut(&timeline, None)?);
        Ok(())
    }

    #[test]
    fn the_rendered_interval_is_the_window_when_there_is_one() -> TestResult {
        let whole = Timecode::new(10, 1)?;
        assert_eq!(rendered(None, whole)?, span(0, 10)?, "sans fenêtre");
        assert_eq!(rendered(Some(span(2, 4)?), whole)?, span(2, 4)?);
        // C'est le début qui compte l'offset d'un `xfade` : zéro sans
        // fenêtre, le bord de la fenêtre sinon.
        assert_eq!(rendered(None, whole)?.start(), Timecode::new(0, 1)?);
        assert_eq!(
            rendered(Some(span(2, 4)?), whole)?.start(),
            span(2, 4)?.start()
        );
        Ok(())
    }

    #[test]
    fn a_null_duration_has_no_rendered_interval() -> TestResult {
        let refused = rendered(None, Timecode::new(0, 1)?);
        assert!(matches!(refused, Err(Error::EmptyTimeline)), "{refused:?}");
        Ok(())
    }

    proptest! {
        /// Les pièces pavent la fenêtre exactement : contiguës depuis son
        /// début, jusqu'à sa fin, chacune incluse dans son segment. Tout
        /// décalage d'une borne casse le pavage, en rationnels exacts.
        #[test]
        fn pieces_tile_the_window_exactly(start in 0..5i64, span in 1..=5i64) {
            let timeline = fixtures::simple_cut()?;
            let start = Timecode::new(start, 2)?;
            let window = TimeRange::new(start, Timecode::new(span, 2)?)?;
            let segments = timeline.segments()?;
            let pieces = pieces(&segments, Some(window))?;
            prop_assert!(!pieces.is_empty(), "la fenêtre est dans [0, 5)");
            let mut cursor = window.start();
            for piece in &pieces {
                prop_assert_eq!(piece.start(), cursor, "contiguës depuis le début");
                cursor = piece.end();
                let held = segments
                    .iter()
                    .find(|segment| segment.range.contains(piece.start()));
                prop_assert!(
                    held.is_some_and(|segment| piece.end() <= segment.range.end()),
                    "incluse dans son segment"
                );
            }
            prop_assert_eq!(cursor, window.end(), "jusqu'à la fin");
        }
    }
}
