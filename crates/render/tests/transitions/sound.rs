//! Le son d'un fondu, mesuré au décibel : où `acrossfade` recolle, et
//! qu'il y recolle **aussi sous une fenêtre**.
//!
//! **Pourquoi un fichier à part.** La place du mélange image vient d'un
//! `offset` que le compilateur écrit noir sur blanc — le début de
//! l'emprise **calée** (`compile/transitions/grid.rs`), ramené au bord
//! de ce qu'on rend. Celle du mélange son vient du `a − d` implicite
//! d'`acrossfade`, où `a` est la longueur propre de la première suite
//! retaillée : deux formules indépendantes, qui ne coïncident que si les
//! poignées sont justes. Le test de fenêtre ne compare que des empreintes
//! d'image ; un décalage d'un seul des deux côtés y passerait inaperçu.
//! La mesure se fait donc dans les **deux** repères, celui du rendu
//! entier et celui de la fenêtre.
//!
//! L'entrant est muet (`COLOURS`) : le son du sortant décroît pendant le
//! mélange et rien ne le remplace, si bien que le niveau lu **est** le
//! gain.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use svarog_media::{FfmpegBinaries, MediaIndex};
use svarog_timeline::{FrameRate, TimeRange, Timecode, Timeline};

use super::common;
use super::common::faded::{COLOURS, graph_of, media, timeline};
use super::{TestResult, at, cross, probe};

/// Le niveau moyen, en dB, de l'intervalle `[start, end)` du son de
/// `file`.
///
/// L'intervalle se taille par `atrim`, non par `-ss` : mesuré, un `-ss`
/// de sortie ne borne pas ce que `volumedetect` voit, et les trois
/// fenêtres du test rendaient alors la même valeur.
fn mean_volume(
    binaries: &FfmpegBinaries,
    file: &Path,
    window: (&str, &str),
) -> Result<f64, Box<dyn StdError>> {
    let (start, end) = window;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "info", "-nostats"]);
    command.arg("-i").arg(file);
    let cut = format!("atrim=start={start}:end={end},volumedetect");
    command.args(["-map", "0:a", "-af", &cut, "-f", "null", "-"]);
    let measured = command.stdin(Stdio::null()).output()?;
    let report = String::from_utf8_lossy(&measured.stderr).into_owned();
    if !measured.status.success() {
        return Err(format!(
            "volumedetect : {} :
{report}",
            measured.status
        )
        .into());
    }
    let level = report
        .rsplit("mean_volume:")
        .next()
        .filter(|_| report.contains("mean_volume:"))
        .ok_or("volumedetect : aucun « mean_volume: »")?;
    let value = level
        .split_whitespace()
        .next()
        .ok_or("volumedetect : « mean_volume: » sans valeur")?;
    Ok(value.parse()?)
}

#[test]
fn the_sound_is_half_amplitude_on_the_cut() -> TestResult {
    // L'entrant est muet : le son du sortant décroît pendant le mélange
    // et rien ne le remplace, si bien que le niveau **est** le gain.
    // Mesuré : plein avant l'emprise, moitié d'amplitude — six décibels
    // sous — sur la coupe, silence après. `acrossfade` recolle toujours
    // à la fin de son premier flux, et ce sont les poignées qui portent
    // le mélange sur la coupe.
    //
    // **La même mesure sous une fenêtre**, et ce n'est pas un doublon :
    // la place du mélange image vient d'un `offset` que `transitions.rs`
    // écrit, celle du mélange son du `a − d` implicite d'`acrossfade`.
    // Deux formules indépendantes, et un décalage d'un seul des deux
    // côtés ne se voyait nulle part — le test de fenêtre ne compare que
    // des empreintes d'image.
    let Some(binaries) = common::ffmpeg("fondu sonore")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-sound")?;
    let (index, first, second) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let timeline = timeline(&index, (first, second), cross(2, 5)?)?;
    // Sans fenêtre, la coupe est à 2 s de la sortie ; sur `[1, 3)`, elle
    // est à 1 s du bord de la fenêtre.
    faded_sound(&binaries, (&timeline, &index), (&dir, "whole"), None)?;
    let window = TimeRange::new(at(1, 1)?, at(2, 1)?)?;
    faded_sound(&binaries, (&timeline, &index), (&dir, "part"), Some(window))?;

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Rend `timeline` sur `window` et mesure le niveau avant, sur et après
/// la coupe, ramenée au repère de ce qu'on rend.
fn faded_sound(
    binaries: &FfmpegBinaries,
    montage: (&Timeline, &MediaIndex),
    output: (&Path, &str),
    window: Option<TimeRange>,
) -> TestResult {
    let (timeline, index) = montage;
    let (dir, name) = output;
    let graph = graph_of(timeline, index, window)?;
    let file = common::render_lossless(binaries, &graph, dir, name)?;
    let cut = 200 - window.map_or(0, |range| centiseconds(range.start()));
    let (start, end) = around(cut, -30);
    let full = mean_volume(binaries, &file, (&start, &end))?;
    let (start, end) = around(cut, -1);
    let level = mean_volume(binaries, &file, (&start, &end))?;
    let (start, end) = around(cut, 24);
    let after = mean_volume(binaries, &file, (&start, &end))?;
    eprintln!("son {name} : avant {full:.1} dB, coupe {level:.1} dB, après {after:.1} dB");
    assert!(
        (level - full + 6.0).abs() <= 1.0,
        "{name} : sur la coupe {level:.1} dB, avant {full:.1} dB"
    );
    assert!(
        after < full - 20.0,
        "{name} : après l'emprise {after:.1} dB"
    );
    Ok(())
}

/// `time` en centièmes de seconde : les instants du test sont tous des
/// multiples de `1/100` s, et les compter en entiers évite d'écrire un
/// flottant là où le dépôt n'en veut pas.
fn centiseconds(time: Timecode) -> i64 {
    time.num() * 100 / i64::from(time.den().get())
}

/// Les deux bornes `atrim` d'un intervalle de 20 ms commençant `offset`
/// centièmes après `cut`.
fn around(cut: i64, offset: i64) -> (String, String) {
    let start = cut + offset;
    (written(start), written(start + 2))
}

/// Un compte de centièmes de seconde, écrit en secondes décimales.
fn written(hundredths: i64) -> String {
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

/// Le `d` de l'`acrossfade` et les poignées viennent de la **même**
/// emprise : ce test garde leur accord, non le calage lui-même.
///
/// `acrossfade` rend `a + b − d`, où `a` et `b` sont les deux suites
/// **poignées comprises**. Depuis SV-284 les poignées valent
/// `ceil(D/2)` trames et non `D/2` (`compile/transitions/grid.rs`) :
/// laisser `d` sur le `D` du domaine pendant que les poignées portent le
/// calage rend un son plus long que l'image d'exactement ce que le
/// calage a ajouté. **Mesuré avec `d = D` et les poignées calées :
/// 5,059938 s de son pour 5,000000 s d'image**, soit une trame et demie
/// d'écart, très au-delà de la tolérance de `1/50` s. C'est cette
/// mutation-là, et elle seule, que ce test tue.
///
/// **Ce qu'il ne garde pas, et son nom le disait à tort** : retirer
/// `grid.rs` **entièrement** le laisse vert. Sans calage, les poignées
/// retombent à `D/2` et `d` à `D` — `2,25 + 3,25 − 0,5`, soit
/// **5,000000 s**, une dérive nulle. Il garde une identité, pas un
/// compte ; le calage, lui, est gardé par le compte de trames sur une
/// source d'une autre cadence (`transitions/counts.rs`,
/// `an_unpinned_fade_piece_miscounts_on_a_source_of_another_cadence`).
///
/// Il choisit `D = 1/2 s` — 12,5 trames, demi-emprise de 6,25 — parce
/// que les deux bornes y sont hors grille : sur `2/5 s`, que
/// [`the_sound_is_half_amplitude_on_the_cut`] rend, le calage est un
/// no-op et la mutation `d = D` ne se verrait pas davantage.
#[test]
fn the_sound_fade_matches_the_handles_it_is_given() -> TestResult {
    let Some(binaries) = common::ffmpeg("largeur calée du son")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-snapped-sound")?;
    let (index, first, second) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let timeline = timeline(&index, (first, second), cross(1, 2)?)?;
    let graph = graph_of(&timeline, &index, None)?;
    // Le MP4, non le Matroska : `ffprobe` rend « N/A » pour la durée du
    // flux vidéo d'un Matroska, et c'est l'écart entre les deux flux qui
    // se mesure ici.
    let file = common::render(&binaries, &graph, &dir, "snapped")?;
    let sound = probe::audio_duration(&binaries, &file)?;
    let image = probe::video_duration(&binaries, &file)?;
    eprintln!("D = 1/2 s : son {sound:?} s, image {image:?} s");
    assert_eq!(image, at(5, 1)?, "l'image");
    // Une demi-trame de tolérance : l'écart qu'un `d = D` laisserait
    // vaut ici une trame et demie, l'emprise calée passant de 12,5 à 14
    // trames.
    let drift = sound.checked_sub(at(5, 1)?)?;
    assert!(
        at(-1, 50)? < drift && drift < at(1, 50)?,
        "le son dure {sound:?} s pour 5 s d'image"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
