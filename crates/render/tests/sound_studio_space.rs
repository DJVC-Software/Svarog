//! Le paquet « Studio son » (SV-548) : l'espace et la voix, lus tels que
//! le dépôt les livre et rendus par un vrai ffmpeg, mesurés au décibel.
//!
//! La réverbération et l'écho font sonner le silence qui suit une voix de
//! synthèse ; la voix d'appareil coupe les graves et les aigus d'un bruit
//! blanc et garde son médium ; la hauteur déplace un sinus d'une octave
//! sans changer la durée du son ni l'heure où il se tait. Les seuils sont
//! des écarts nets, pas les valeurs que le manifeste donne : retirer un
//! effet fait tomber son épreuve.

// Les mesures se disent au lecteur du journal.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::path::Path;

use svarog_media::FfmpegBinaries;

mod common;
mod sound_studio {
    pub mod studio;
}

use sound_studio::studio::{Set, VOICE, WHITE, applied, detected, level, rendered, window};

type TestResult = Result<(), Box<dyn StdError>>;

#[test]
fn the_reverberation_tail_grows_from_the_small_room_to_the_cathedral() -> TestResult {
    let Some(binaries) = common::ffmpeg("réverbération")? else {
        return Ok(());
    };
    let (tail, spoken) = (window(1.02, 1.9), window(0.2, 0.9));
    let plain = rendered(&binaries, "reverb-nu", VOICE, Vec::new())?;
    let mut tails = vec![level(&binaries, &plain, &tail)?];
    for room in ["piece", "salle", "cathedrale"] {
        let effect = applied("reverberation", &[Set::Choice("room", room)])?;
        let file = rendered(&binaries, &format!("reverb-{room}"), VOICE, vec![effect])?;
        tails.push(level(&binaries, &file, &tail)?);
        let (voice, kept) = (
            level(&binaries, &plain, &spoken)?,
            level(&binaries, &file, &spoken)?,
        );
        eprintln!("{room} : voix {voice:.1} → {kept:.1} dB");
        assert!(
            (kept - voice).abs() < 4.0,
            "{room} : la voix garde son niveau"
        );
    }
    eprintln!("queue après la voix : {tails:.1?} dB (nu, pièce, salle, cathédrale)");
    assert!(tails[0] < -80.0, "sans effet, le silence");
    assert!(tails[1] > tails[0] + 10.0, "la petite pièce a une queue");
    assert!(tails[2] > tails[1] + 6.0, "la salle sonne plus longtemps");
    assert!(tails[3] > tails[2] + 6.0, "la cathédrale plus encore");
    Ok(())
}

/// Les niveaux du son de `file` de 1,05 à 1,2 s et de 1,8 à 1,95 s. Au
/// délai de 250 ms, la première répétition finit à 1,25 s, la troisième à
/// 1,75 s, la quatrième à 2 s.
fn echoes(binaries: &FfmpegBinaries, file: &Path) -> Result<[f64; 2], Box<dyn StdError>> {
    Ok([
        level(binaries, file, &window(1.05, 1.2))?,
        level(binaries, file, &window(1.8, 1.95))?,
    ])
}

#[test]
fn the_echo_sounds_after_the_voice_and_longer_with_more_repeats() -> TestResult {
    let Some(binaries) = common::ffmpeg("écho")? else {
        return Ok(());
    };
    let [plain_first, plain_late] = echoes(
        &binaries,
        &rendered(&binaries, "echo-nu", VOICE, Vec::new())?,
    )?;
    let repeated = |repeats: &str| -> Result<[f64; 2], Box<dyn StdError>> {
        let set = [
            Set::Choice("delay", "moyen"),
            Set::Choice("repeats", repeats),
        ];
        let effect = vec![applied("echo", &set)?];
        echoes(
            &binaries,
            &rendered(&binaries, &format!("echo-{repeats}"), VOICE, effect)?,
        )
    };
    let ([one_first, one_late], [four_first, four_late]) = (repeated("une")?, repeated("quatre")?);
    eprintln!(
        "écho [après 1,05 s, après 1,8 s] : nu [{plain_first:.1}, {plain_late:.1}], \
         une [{one_first:.1}, {one_late:.1}], quatre [{four_first:.1}, {four_late:.1}] dB"
    );
    assert!(
        plain_first < -80.0 && plain_late < -80.0,
        "sans effet, le silence"
    );
    assert!(one_first > -45.0, "une répétition sonne après la voix");
    assert!(one_late < -70.0, "une seule répétition : plus rien à 1,8 s");
    assert!(
        four_first > -45.0 && four_late > -65.0,
        "la quatrième sonne encore"
    );
    Ok(())
}

/// Les niveaux des graves (sous 150 Hz), des aigus (au-dessus de 7 kHz)
/// et du médium (l'octave autour de 1 kHz) du son de `file`.
fn bands(binaries: &FfmpegBinaries, file: &Path) -> Result<Vec<f64>, Box<dyn StdError>> {
    [
        "lowpass=f=150,lowpass=f=150",
        "highpass=f=7000,highpass=f=7000",
        "bandpass=f=1000:width_type=o:w=0.5",
    ]
    .iter()
    .map(|band| level(binaries, file, band))
    .collect()
}

#[test]
fn the_device_voice_cuts_the_lows_and_highs_and_keeps_the_middle() -> TestResult {
    let Some(binaries) = common::ffmpeg("voix d'appareil")? else {
        return Ok(());
    };
    let plain = bands(
        &binaries,
        &rendered(&binaries, "appareil-nu", WHITE, Vec::new())?,
    )?;
    for device in ["telephone", "radio", "talkie"] {
        let effect = applied("appareil", &[Set::Choice("device", device)])?;
        let file = rendered(
            &binaries,
            &format!("appareil-{device}"),
            WHITE,
            vec![effect],
        )?;
        let after = bands(&binaries, &file)?;
        eprintln!("{device} [graves, aigus, médium] : {plain:.1?} → {after:.1?} dB");
        assert!(after[0] < plain[0] - 20.0, "{device} : les graves tombent");
        assert!(after[1] < plain[1] - 20.0, "{device} : les aigus tombent");
        assert!(after[2] > plain[2] - 4.0, "{device} : le médium reste");
    }
    Ok(())
}

/// Un la de 440 Hz qui sonne la première seconde, puis se tait.
const NOTE: &str = "aevalsrc=if(lt(t\\,1)\\,0.3*sin(2*PI*440*t)\\,0):s=48000";

/// Le niveau de la note de `file` à `f` Hz, au milieu de la note.
fn at(binaries: &FfmpegBinaries, file: &Path, f: u32) -> Result<f64, Box<dyn StdError>> {
    let band = format!("bandpass=f={f}:width_type=q:w=8");
    level(
        binaries,
        file,
        &format!("{},{band},{band}", window(0.2, 0.8)),
    )
}

#[test]
fn the_pitch_moves_a_note_by_an_octave_and_keeps_its_length_and_timing() -> TestResult {
    let Some(binaries) = common::ffmpeg("hauteur")? else {
        return Ok(());
    };
    let plain = rendered(&binaries, "hauteur-nu", NOTE, Vec::new())?;
    let (_, samples) = detected(&binaries, &plain, "anull")?;
    let (end, after) = (window(0.85, 0.98), window(1.1, 2.9));
    for (pitch, target) in [(12, 880), (-12, 220)] {
        let effect = applied("hauteur", &[Set::Number("pitch", pitch)])?;
        let file = rendered(&binaries, &format!("hauteur{pitch}"), NOTE, vec![effect])?;
        let moved = [
            at(&binaries, &plain, target)?,
            at(&binaries, &file, target)?,
        ];
        let left = [at(&binaries, &plain, 440)?, at(&binaries, &file, 440)?];
        let ending = [
            level(&binaries, &plain, &end)?,
            level(&binaries, &file, &end)?,
        ];
        let (silence, length) = detected(&binaries, &file, &after)?;
        eprintln!(
            "{pitch} demi-tons : {target} Hz {moved:.1?} dB, 440 Hz {left:.1?} dB, fin de la note \
             {ending:.1?} dB, après {silence:.1} dB, {length} échantillons pour {samples}"
        );
        assert!(
            moved[1] > moved[0] + 20.0,
            "{pitch} : la note sonne à {target} Hz"
        );
        assert!(
            left[1] < left[0] - 20.0,
            "{pitch} : elle ne sonne plus à 440 Hz"
        );
        assert!(
            ending[1] > ending[0] - 3.0,
            "{pitch} : elle sonne jusqu'à sa fin"
        );
        assert!(silence < -70.0, "{pitch} : et se tait à son heure");
        assert_eq!(length, samples, "{pitch} : le son garde sa durée");
    }
    Ok(())
}
