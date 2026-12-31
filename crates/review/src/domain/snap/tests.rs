//! L'aimant éprouvé à l'échelle d'une vue neuve, 40 pixels par seconde, sauf
//! où l'épreuve nomme un autre cran : un pixel y vaut 1/40 s, et chaque
//! instant tiré est écrit à la main en secondes depuis ses pixels. Les
//! attendus le sont en trames, jamais tirés de la portée que le code lit ;
//! la cadence est celle que la scène lit d'une page.

use std::error::Error as StdError;

use serde_json::Value;
use svarog_timeline::{FrameRate, Timecode};

use super::*;
use crate::domain::{Extent, Page, Scene, ZoomStep};

type TestResult = Result<(), Box<dyn StdError>>;

const TEST_100: &str = include_str!("../scene/tests/test-100.json");
const TEST_MEDIA: &str = include_str!("../scene/tests/test-media.json");

fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// La cadence que lit la scène du projet de test, sa page portant `rate`.
fn read_rate(rate: &str) -> Result<FrameRate, Box<dyn StdError>> {
    let mut reply: Value = serde_json::from_str(TEST_100)?;
    reply["frame_rate"] = Value::from(rate);
    let page: Page = serde_json::from_value(reply)?;
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Scene::assemble(vec![page], vec![media])?.frame_rate())
}

/// Plan3 commence à 6 s ; tiré de 12 pixels vers la droite, il est à
/// 63/10 s, 151,2 trames à 24 i/s. Le serveur refuse 63/10 en `off_frame`
/// et nomme lui-même la trame 151 : 151/24 s. Le bord où finit plan2, 6 s,
/// est à 12 pixels, hors de portée.
///
/// Les mutations qu'il tue : la position brute rendue au lieu de la trame ;
/// la portée doublée, qui ramène plan3 sur le bord de plan2.
#[test]
fn twelve_pixels_from_six_seconds_at_twenty_four_land_on_frame_151() -> TestResult {
    let view = Viewport::default();
    let raw = at(6, 1)?.checked_add(view.span_of(12))?;
    assert_eq!(raw, at(63, 10)?);
    let magnet = Magnet::new(read_rate("24/1")?, view);
    assert_eq!(magnet.snap(raw, &[at(6, 1)?])?, at(151, 24)?);
    Ok(())
}

/// Une page à 24000/1001 : chaque instant rendu d'un glissé de −200 à 200
/// pixels depuis 6 s est une trame de cette cadence, et 12 pixels donnent
/// la trame 151, 151 151/24 000 s.
///
/// La mutation qu'il tue : la cadence écrite à 24/1, dont la trame 151,
/// 151/24 s, tombe entre deux trames de 24000/1001.
#[test]
fn every_snapped_instant_is_a_frame_of_the_rate_the_page_names() -> TestResult {
    let view = Viewport::default();
    let magnet = Magnet::new(read_rate("24000/1001")?, view);
    let ntsc = FrameRate::new(24_000, 1_001)?;
    for pixels in -200..=200 {
        let raw = at(6, 1)?.checked_add(view.span_of(pixels))?;
        let snapped = magnet.snap(raw, &[])?;
        let frame = snapped.frames_at(ntsc);
        assert!(frame.is_ok(), "{pixels} px : {snapped:?}, {frame:?}");
    }
    assert_eq!(magnet.snap(at(63, 10)?, &[])?, at(151_151, 24_000)?);
    Ok(())
}

/// 3/10 s à 25 i/s font 7,5 trames : la suivante, 8/25 s. De l'autre côté
/// de zéro, −7,5 trames donnent −7, et −7,75 donnent −8.
///
/// Les mutations qu'il tue : l'égalité donnée à la trame précédente, qui
/// rend 7/25 s ; la division tronquée vers zéro au lieu de `div_euclid`,
/// qui rend −7/25 s pour −31/100 s.
#[test]
fn a_tie_goes_to_the_next_frame_on_both_sides_of_zero() -> TestResult {
    let magnet = Magnet::new(read_rate("25/1")?, Viewport::default());
    assert_eq!(magnet.snap(at(3, 10)?, &[])?, at(8, 25)?);
    assert_eq!(magnet.snap(at(-3, 10)?, &[])?, at(-7, 25)?);
    assert_eq!(magnet.snap(at(-31, 100)?, &[])?, at(-8, 25)?);
    Ok(())
}

/// Le bord d'un voisin à 7 s, et l'instant tiré 5, 6 puis 7 pixels avant
/// lui : 55/8 s, 137/20 s, 273/40 s ; puis 5 pixels après, 57/8 s. 55/8 et
/// 57/8 sont eux-mêmes des trames à 24 i/s, la 165 et la 171 : sans
/// l'aimant, ils resteraient où ils sont. À 7 pixels, l'instant va à sa
/// trame la plus proche, la 164, 41/6 s.
///
/// Les mutations qu'il tue : l'aimant retiré ; sa portée rétrécie sous six
/// pixels, ou élargie au-delà ; la borne de six pixels exclue ; l'écart
/// pris avec son signe, qui tient tout instant d'après le bord.
#[test]
fn an_edge_holds_the_instant_up_to_six_pixels_away() -> TestResult {
    let magnet = Magnet::new(read_rate("24/1")?, Viewport::default());
    let edge = [at(7, 1)?];
    assert_eq!(magnet.snap(at(55, 8)?, &edge)?, at(7, 1)?);
    assert_eq!(magnet.snap(at(137, 20)?, &edge)?, at(7, 1)?);
    assert_eq!(magnet.snap(at(273, 40)?, &edge)?, at(41, 6)?);
    assert_eq!(magnet.snap(at(57, 8)?, &edge)?, at(7, 1)?);
    assert_eq!(magnet.snap(at(287, 40)?, &edge)?, at(43, 6)?);
    Ok(())
}

/// La portée suit l'échelle : à 80 pixels par seconde, un cran plus près,
/// six pixels font 3/40 s. Le bord à 7 s tient l'instant tiré 5 pixels
/// avant lui, 111/16 s, qui seul irait à la trame 167 ; il ne tient pas
/// celui tiré 7 pixels avant, 553/80 s, qui va à la trame 166, 83/12 s,
/// et qu'une portée prise à 40 pixels par seconde, 3/20 s, tiendrait.
///
/// La mutation qu'il tue : la portée comptée à l'échelle d'une vue neuve
/// au lieu de celle de la vue.
#[test]
fn the_reach_is_six_pixels_at_the_scale_of_the_view() -> TestResult {
    let extent = Extent {
        start: Timecode::ZERO,
        end: at(11, 1)?,
    };
    let closer = Viewport::default().zoomed(ZoomStep::In, 0, extent);
    let magnet = Magnet::new(read_rate("24/1")?, closer);
    let edge = [at(7, 1)?];
    assert_eq!(magnet.snap(at(111, 16)?, &edge)?, at(7, 1)?);
    assert_eq!(magnet.snap(at(553, 80)?, &edge)?, at(83, 12)?);
    Ok(())
}

/// Deux bords à portée de 139/20 s : 7 s à 2 pixels, 55/8 s à 3 pixels.
/// Le plus proche l'emporte, dans quelque ordre qu'ils soient nommés. Puis
/// deux bords à égale distance de 7 s, une trame avant et une après : le
/// plus précoce l'emporte.
///
/// Les mutations qu'il tue : le premier bord à portée retenu ; le plus
/// lointain ; l'égalité donnée au plus tardif.
#[test]
fn the_nearest_edge_in_reach_wins_and_the_earlier_on_a_tie() -> TestResult {
    let magnet = Magnet::new(read_rate("24/1")?, Viewport::default());
    let raw = at(139, 20)?;
    for edges in [[at(55, 8)?, at(7, 1)?], [at(7, 1)?, at(55, 8)?]] {
        assert_eq!(magnet.snap(raw, &edges)?, at(7, 1)?, "{edges:?}");
    }
    for edges in [[at(167, 24)?, at(169, 24)?], [at(169, 24)?, at(167, 24)?]] {
        assert_eq!(magnet.snap(at(7, 1)?, &edges)?, at(167, 24)?, "{edges:?}");
    }
    Ok(())
}

/// Un projet ouvert malgré ses violations : un bord à 701/100 s, entre deux
/// trames de 24 i/s, à 2,4 pixels de 139/20 s. Il tient l'instant, qui
/// passe ensuite à sa trame la plus proche, la 168 : 7 s. Seul, 139/20 s
/// irait à la 167.
///
/// La mutation qu'il tue : la cible rendue telle quelle, que le serveur
/// refuserait en `off_frame`.
#[test]
fn an_edge_off_the_frames_still_lands_on_a_frame() -> TestResult {
    let magnet = Magnet::new(read_rate("24/1")?, Viewport::default());
    assert_eq!(magnet.snap(at(139, 20)?, &[at(701, 100)?])?, at(7, 1)?);
    assert_eq!(magnet.snap(at(139, 20)?, &[])?, at(167, 24)?);
    Ok(())
}
