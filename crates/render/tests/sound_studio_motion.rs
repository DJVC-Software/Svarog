//! Le paquet « Studio son » (SV-548) : les effets qui bougent — chœur,
//! doublage, flanger, phaser, trémolo, vibrato —, rendus par un vrai
//! ffmpeg sur un sinus pur de 1 kHz.
//!
//! Un sinus pur n'a d'énergie qu'à sa fréquence : deux coupe-bandes
//! étroits l'y effacent, et il ne reste que le silence. Un effet qui
//! module le retard, la phase ou le niveau étale le sinus autour de sa
//! fréquence, et ce qu'il étale passe les coupe-bandes. Un écho, qui ne
//! module rien, n'en passe pas : la mesure dit « ça bouge », pas « ça
//! change ». Retirer l'effet fait tomber son épreuve.

// Les mesures se disent au lecteur du journal.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;

mod common;
mod sound_studio {
    pub mod studio;
}

use sound_studio::studio::{SINE, Set, applied, level, rendered, window};

type TestResult = Result<(), Box<dyn StdError>>;

/// Ce qui sonne hors de 1 kHz, loin des bords du clip.
fn beside() -> String {
    let notch = "bandreject=f=1000:width_type=h:w=3";
    format!("{notch},{notch},{}", window(1.0, 2.8))
}

/// Le niveau hors de 1 kHz du sinus, sans puis sous l'effet `effect`
/// réglé par `values`, rendus sous le nom `name` ; `None` sans ffmpeg.
fn spread(
    name: &str,
    effect: &str,
    values: &[Set],
) -> Result<Option<(f64, f64)>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let plain = rendered(&binaries, &format!("{name}-nu"), SINE, Vec::new())?;
    let applied = vec![applied(effect, values)?];
    let moved = rendered(&binaries, name, SINE, applied)?;
    let levels = (
        level(&binaries, &plain, &beside())?,
        level(&binaries, &moved, &beside())?,
    );
    eprintln!(
        "{name} : hors de 1 kHz {:.1} → {:.1} dB",
        levels.0, levels.1
    );
    Ok(Some(levels))
}

/// Vrai si l'effet a étalé le sinus de 30 dB au moins.
fn moves(levels: Option<(f64, f64)>) -> bool {
    levels.is_none_or(|(plain, moved)| plain < -80.0 && moved > plain + 30.0)
}

#[test]
fn the_choir_spreads_a_pure_tone() -> TestResult {
    assert!(
        moves(spread("choeur", "choeur", &[])?),
        "le chœur module le sinus"
    );
    Ok(())
}

#[test]
fn the_doubling_spreads_a_pure_tone() -> TestResult {
    assert!(
        moves(spread("doublage", "doublage", &[])?),
        "le doublage module le sinus"
    );
    Ok(())
}

#[test]
fn the_flanger_spreads_a_pure_tone() -> TestResult {
    assert!(
        moves(spread("flanger", "flanger", &[])?),
        "le flanger module le sinus"
    );
    Ok(())
}

#[test]
fn the_phaser_spreads_a_pure_tone() -> TestResult {
    assert!(
        moves(spread("phaser", "phaser", &[])?),
        "le phaser module le sinus"
    );
    Ok(())
}

#[test]
fn the_tremolo_alone_spreads_a_pure_tone() -> TestResult {
    let set = [Set::Number("tremolo", 50), Set::Number("vibrato", 0)];
    assert!(
        moves(spread("tremolo", "modulation", &set)?),
        "le trémolo module le niveau"
    );
    Ok(())
}

#[test]
fn the_vibrato_alone_spreads_a_pure_tone() -> TestResult {
    let set = [Set::Number("tremolo", 0), Set::Number("vibrato", 30)];
    assert!(
        moves(spread("vibrato", "modulation", &set)?),
        "le vibrato module la hauteur"
    );
    Ok(())
}
