//! Ce que la **cadence de la source** fait au compte de trames d'une
//! timeline irréprochable, et les deux nœuds qui le tiennent.
//!
//! Caler les bornes sur la trame ne suffit pas : `fps` rééchantillonne
//! depuis la grille de la source. Mesuré avant l'épinglage
//! (`compile/pin.rs`) sur la fixture à huit pièces : **51 trames** d'une
//! source à 30 i/s, 51 à 30000/1001, **54** à 12 i/s.
//!
//! Et l'épinglage lui-même a une condition, que le second test mesure :
//! `tpad=stop_mode=clone` n'a rien à cloner quand `trim` n'a capté aucune
//! trame de source. C'est `compile/capture.rs` qui la tient.

use std::fs;

use svarog_timeline::Timecode;

use super::common;
use super::{TestResult, imported, measure, rendered, starts, tiled, total};

/// Les quatre grilles de source que le dépôt éprouve : celle de la
/// timeline, deux plus denses, une deux fois moins dense.
const RATES: [&str; 4] = ["25", "30", "30000/1001", "12"];

/// **Deux jeux de débuts de source, et il en faut deux** : sur des
/// secondes rondes, `trim=end_frame` seul suffirait, et retirer le `tpad`
/// ne se verrait pas. Aux débuts décalés de 7 ms, une source à 12 i/s
/// n'a pas assez de trames à donner — mesuré, une pièce de 11 trames en
/// sort 10, une de 8 en sort 6 — et c'est `tpad`, qui clone la dernière,
/// qui les rend.
#[test]
fn the_same_eight_pieces_read_from_another_source_grid_still_render_fifty() -> TestResult {
    let Some(binaries) = common::ffmpeg("trames, autres cadences")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-grids")?;
    let two = Timecode::new(2, 1)?;
    for values in [
        [(0, 1), (1, 1), (2, 1), (3, 1)],
        [(7, 1_000), (1_007, 1_000), (2_007, 1_000), (3_007, 1_000)],
    ] {
        let at = starts(values)?;
        for rate in RATES {
            let measured = measure(&binaries, &dir, rate, at)?;
            assert_eq!(measured.frames, total()?, "{rate} i/s, débuts {values:?}");
            assert_eq!(measured.container, two, "{rate} i/s, débuts {values:?}");
            assert_eq!(measured.audio, two, "{rate} i/s, débuts {values:?} : son");
        }
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Les six trous et six morceaux de **deux trames** de la timeline : 24
/// trames, 0,96 s, chaque borne sur la grille.
const SHORT: [i64; 6] = [2; 6];

/// Une pièce plus courte qu'une trame de la **source** capte quand même
/// une trame, et la branche n'est pas vide.
///
/// Le cas que la fixture à huit pièces ne peut pas atteindre : ses
/// morceaux font 8 à 13 trames de timeline, soit 0,32 à 0,52 s, toujours
/// plus qu'une trame d'une source à 12 i/s (1/12 s). Ici chaque morceau
/// dure 0,08 s et commence à 0,0854 s + k, entre deux trames de la
/// source : `trim=start=0.0854:end=0.1654` ne capte **rien**, `tpad` n'a
/// rien à cloner et `trim=end_frame=2` ne fabrique rien.
///
/// Mesuré sur ffmpeg 9.0.1, sans `compile/capture.rs` : **12 trames** pour
/// 24, soit 0,480000 s d'image contre 0,960000 s de son — 480 ms d'écart,
/// quatre fois les 120 ms que ce ticket ferme. Les trois autres cadences
/// et les débuts entiers, eux, passaient déjà : c'est la densité de la
/// source **et** un début hors de sa grille qu'il faut, ensemble.
#[test]
fn a_piece_shorter_than_a_source_frame_still_renders_its_frames() -> TestResult {
    let Some(binaries) = common::ffmpeg("pièce sous la trame de source")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-short")?;
    let expected = usize::try_from(SHORT.iter().sum::<i64>() * 2)?;
    let short = Timecode::new(96, 100)?;
    let mut at = [Timecode::ZERO; 6];
    for (rank, slot) in at.iter_mut().enumerate() {
        *slot = Timecode::new(854, 10_000)?.checked_add(Timecode::new(i64::try_from(rank)?, 1)?)?;
    }
    for rate in RATES {
        let (index, media) = imported(&binaries, &dir, rate)?;
        let timeline = tiled(&index, media, &at, (&SHORT, &SHORT))?;
        assert_eq!(timeline.duration(), short, "la fixture dure 0,96 s");
        let name = format!("court-{}", rate.replace('/', "-"));
        let measured = rendered(&binaries, &timeline, &index, (&dir, &name))?;
        assert_eq!(
            measured.frames, expected,
            "{rate} i/s : le compte de trames"
        );
        assert_eq!(measured.container, short, "{rate} i/s : la durée");
        assert_eq!(measured.audio, short, "{rate} i/s : le son");
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
