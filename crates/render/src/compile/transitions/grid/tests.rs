//! Ce que le calage fait d'une emprise, durée par durée et cadence par
//! cadence : il n'y a rien à rendre ici, seulement une borne à lire.

use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// L'emprise `[start, start + width)` calée à 25 i/s.
fn snap(start: (i64, u32), width: (i64, u32)) -> Result<TimeRange, Box<dyn StdError>> {
    let reach = TimeRange::new(at(start.0, start.1)?, at(width.0, width.1)?)?;
    Ok(snapped(reach, FrameRate::FPS_25)?)
}

/// `D = 1/25 s` posé sur la coupe de 2 s : emprise `[1,98 ; 2,02)`,
/// une demi-trame de chaque côté. La fenêtre de trames qui la
/// contient est `[1,96 ; 2,04)`.
#[test]
fn the_rendered_reach_is_the_smallest_whole_frame_window_containing_the_footprint() -> TestResult {
    let snapped = snap((99, 50), (1, 25))?;
    assert_eq!(snapped.start(), at(49, 25)?, "{snapped:?}");
    assert_eq!(snapped.end(), at(51, 25)?, "{snapped:?}");
    Ok(())
}

/// `D = 2/5 s` : demi-emprise de cinq trames pleines. Rien à caler,
/// donc rien de calé — sans quoi une durée sans défaut paierait
/// l'élargissement de celles qui en ont un.
#[test]
fn a_footprint_already_on_the_grid_is_left_alone() -> TestResult {
    let snapped = snap((9, 5), (2, 5))?;
    assert_eq!(snapped.start(), at(9, 5)?, "{snapped:?}");
    assert_eq!(snapped.end(), at(11, 5)?, "{snapped:?}");
    Ok(())
}

/// Sur une coupe qui tombe sur la trame, la fenêtre calée reste
/// **centrée** : les deux poignées montent du même nombre de trames.
///
/// C'est le critère de SV-075 — le mélange est à mi-course sur la
/// coupe — et il tombe si l'une des deux bornes se cale au plus
/// proche plutôt que vers l'extérieur.
#[test]
fn a_grid_cut_keeps_the_rendered_reach_centred() -> TestResult {
    // `D = 1 s` sur la coupe de 2 s : emprise `[1,5 ; 2,5)`, demi-
    // emprise de 12,5 trames.
    let cut = at(2, 1)?;
    let snapped = snap((3, 2), (1, 1))?;
    let head = cut.checked_sub(snapped.start())?;
    let tail = snapped.end().checked_sub(cut)?;
    assert_eq!(head, tail, "{snapped:?}");
    assert_eq!(head, at(13, 25)?, "{snapped:?}");
    Ok(())
}

/// Une cadence fractionnaire n'a pas de cas à part : la grille est
/// celle de la sortie, quelle qu'elle soit.
#[test]
fn a_fractional_rate_snaps_to_its_own_grid() -> TestResult {
    // 30000/1001 : la trame 59 commence à 59059/30000 s, la 60 à
    // 1001/500 s. Une emprise d'un millième de seconde autour de 2 s
    // tombe entre les deux.
    let reach = TimeRange::new(at(1_999, 1_000)?, at(1, 500)?)?;
    let snapped = snapped(reach, FrameRate::FPS_29_97)?;
    assert_eq!(snapped.start(), at(59_059, 30_000)?, "{snapped:?}");
    assert_eq!(snapped.end(), at(1_001, 500)?, "{snapped:?}");
    Ok(())
}

/// Une emprise aux bornes du type déborde plutôt que de paniquer.
#[test]
fn a_reach_beyond_the_type_is_an_overflow() -> TestResult {
    let reach = TimeRange::new(at(i64::MAX - 1, 1)?, at(1, 1)?)?;
    let refused = snapped(reach, FrameRate::FPS_25);
    assert!(
        matches!(refused, Err(Error::TimeOverflow { .. })),
        "{refused:?}"
    );
    Ok(())
}

/// Le débordement de la **fin** seule, que le cas ci-dessus
/// n'atteint pas : il échoue dès `below`, et le `checked_add` d'
/// [`above`] n'était exercé par rien — une mutation en `frame + 1`
/// restait verte sur la barrière entière et livrait en `release` un
/// numéro de trame négatif par repli silencieux.
///
/// La géométrie qui l'atteint : à 5 i/s, `3689348814741910323/2` s
/// est contenu par la trame `i64::MAX` — `frame_containing` calcule
/// en `i128` — sans en être le début, si bien que `above` demande la
/// suivante.
#[test]
fn a_reach_whose_end_alone_overflows_is_an_overflow() -> TestResult {
    let rate = FrameRate::new(5, 1)?;
    let end = at(3_689_348_814_741_910_323, 2)?;
    assert_eq!(end.frame_containing(rate)?, i64::MAX, "la trame de fin");
    assert_eq!(at(0, 1)?.frame_containing(rate)?, 0, "celle du début");
    let refused = snapped(TimeRange::new(at(0, 1)?, end)?, rate);
    assert!(
        matches!(refused, Err(Error::TimeOverflow { .. })),
        "{refused:?}"
    );
    Ok(())
}
