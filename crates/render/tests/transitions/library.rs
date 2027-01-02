//! La bibliothèque de transitions (SV-444) rendue pour de vrai : chaque
//! forme passe par `xfade`, et le sens d'un volet est celui que le
//! domaine nomme.
//!
//! **Le sens se lit sur l'image, non sur le nom du filtre.** Un
//! `WipeFromLeft` s'écrit `wiperight` (`compile/fade/xfade.rs`) : seul un
//! pixel pris de chaque côté de l'image, à mi-durée, dit si la
//! traduction est juste. La mi-durée est la coupe : l'emprise est
//! centrée (`timeline/transition.rs`).

use svarog_timeline::{FrameRate, TimeRange, Transition, TransitionKind};

use super::common;
use super::common::faded::{COLOURS, graph_of, media, timeline};
use super::{GREEN, RED, TOLERANCE, TestResult, at, close};

/// La trame de la coupe de 2 s à 25 i/s, milieu du mélange.
const CUT: usize = 50;

/// Un pixel du quart gauche et un du quart droit de l'image, sur la
/// ligne du milieu. Le 4:3 des sources est posé en `[80, 560)` dans le
/// 16:9 de la sortie, entre deux bandes noires.
const SIDES: [(u32, u32); 2] = [(200, 180), (440, 180)];

/// Une forme de `2/5` s : dix trames, la coupe tombe au milieu de la
/// cinquième et de la sixième.
fn shaped(kind: TransitionKind) -> Result<Transition, Box<dyn std::error::Error>> {
    Ok(Transition {
        kind,
        duration: at(2, 5)?,
    })
}

#[test]
fn halfway_through_a_wipe_from_the_left_the_left_half_is_the_incoming_shot() -> TestResult {
    let Some(binaries) = common::ffmpeg("volet depuis la gauche")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-wipe")?;
    let (index, first, second) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    let wipe = shaped(TransitionKind::WipeFromLeft)?;
    let timeline = timeline(&index, (first, second), wipe)?;
    let graph = graph_of(&timeline, &index, None)?;
    let file = common::render_lossless(&binaries, &graph, &dir, "wipe")?;
    let [left, right] = SIDES;
    let incoming = common::probe::pixel(&binaries, &file, CUT, left)?;
    let outgoing = common::probe::pixel(&binaries, &file, CUT, right)?;
    eprintln!("volet, trame {CUT} : gauche {incoming:?}, droite {outgoing:?}");
    assert!(close(incoming, GREEN, TOLERANCE), "gauche : {incoming:?}");
    assert!(close(outgoing, RED, TOLERANCE), "droite : {outgoing:?}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn every_kind_of_the_library_renders_through_xfade() -> TestResult {
    let Some(binaries) = common::ffmpeg("bibliothèque de transitions")? else {
        return Ok(());
    };
    let dir = common::temp_dir("transitions-library")?;
    let (index, first, second) = media(&binaries, &dir, COLOURS, FrameRate::FPS_25)?;
    // Deux secondes autour de la coupe suffisent : la trame 0 est 1 s, la
    // dernière 2,96 s, toutes deux hors de l'emprise `[1,8 ; 2,2)`.
    let window = TimeRange::new(at(1, 1)?, at(2, 1)?)?;
    for kind in TransitionKind::ALL {
        let timeline = timeline(&index, (first, second), shaped(kind.clone())?)?;
        let graph = graph_of(&timeline, &index, Some(window))?;
        let name = format!("{kind:?}");
        let file = common::render_lossless(&binaries, &graph, &dir, &name)?;
        let before = common::probe::pixel(&binaries, &file, 0, SIDES[0])?;
        let after = common::probe::pixel(&binaries, &file, 49, SIDES[0])?;
        assert!(close(before, RED, TOLERANCE), "{name} avant : {before:?}");
        assert!(close(after, GREEN, TOLERANCE), "{name} après : {after:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
