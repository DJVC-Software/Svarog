//! Ce que le nœud de grille (`compile/concat.rs`) ne déplace **pas**.
//!
//! Sa garantie de sûreté est la neutralité : sur un montage sans pièce
//! d'une trame, aucune trame ne bouge. L'en-tête de `compile/concat.rs`
//! la publie sur cinq montages, dont quatre à cadence **fractionnaire**,
//! et rien ne la gardait à cette cadence-là — `frames/grids.rs` ne fait
//! varier que la cadence des **sources**, et la seule épreuve à cadence
//! de timeline fractionnaire, `frames/residue.rs`, ne rend que six
//! trames.
//!
//! C'est pourtant là qu'est le risque : l'écart que le nœud écrit vaut
//! `(den/num)/TB`, non entier dans la plupart des bases de temps de
//! lien, et `PREV_OUTPTS + écart` peut dériver d'une trame à l'autre.
//!
//! Cent vingt trames plutôt que six, et sur des pièces **ordinaires** :
//! ce que le nœud y fait ne se confond plus avec ce qu'il répare, aucune
//! pièce n'y valant une seule trame. Ce test passe donc avec le nœud
//! **retiré** — mesuré — et c'est voulu : ce qu'il garde n'est pas sa
//! présence mais sa neutralité. C'est l'écart écrit qui le fait tomber.

use std::fs;

use svarog_timeline::{FrameRate, Timecode};

use super::common;
use super::runs::{Shape, run_of};
use super::{TestResult, imported, rendered};

/// Les pièces ordinaires de la suite.
const PIECES: i64 = 20;

/// Les trames de timeline que chaque pièce occupe : assez peu pour que
/// la suite ait dix-neuf jonctions, assez pour qu'aucune pièce ne soit
/// celle d'une trame que ce ticket a fermée.
const SPAN: i64 = 6;

/// Cent vingt trames de pièces ordinaires sur une timeline à 30000/1001
/// rendent leur compte **et** leur durée exacte : le nœud n'y déplace
/// rien.
///
/// Le compte seul ne garderait rien : c'est la durée qui voit la dérive,
/// le compte restant juste des deux côtés. Mesuré, un écart écrit en dur
/// `1/25` sur cette timeline-là rend les mêmes 120 trames et **4,804800
/// s** pour 4,004000 — huit cents millisecondes, quand la même mutation
/// n'en coûte que 33 sur les six trames de `frames/residue.rs`.
#[test]
fn a_hundred_and_twenty_ordinary_frames_on_a_fractional_grid_do_not_move() -> TestResult {
    let Some(binaries) = common::ffmpeg("neutralité à cadence fractionnaire")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-neutral-ntsc")?;
    let (index, media) = imported(&binaries, &dir, "25")?;
    let shape = Shape {
        rate: FrameRate::FPS_29_97,
        span: SPAN,
        count: PIECES,
        muted: false,
    };
    let timeline = run_of(&index, media, &shape)?;
    // L'attendu se compte sur la fixture, jamais à côté d'elle ; la
    // durée reste écrite, 1001/250 s ne dépendant d'aucun code sous test.
    let expected = usize::try_from(PIECES * SPAN)?;
    assert_eq!(expected, 120, "prémisse perdue : la fixture a bougé");
    let measured = rendered(&binaries, &timeline, &index, (&dir, "neutre"))?;
    assert_eq!(measured.frames, expected, "le compte de trames");
    assert_eq!(
        measured.video,
        // 120 × 1001/30000 s, la seule durée de ce fichier qui s'écrive
        // en microsecondes exactes.
        Timecode::new(1_001, 250)?,
        "4,004000 s d'image"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
