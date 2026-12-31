//! L'échelle éprouvée aux bornes : zoom extrême, instant négatif, timeline
//! vide, instant lointain, scène qui déborde de zéro et de sa durée.
//!
//! Chaque attendu est écrit à la main, jamais tiré des constantes que le
//! code lit ; les abscisses attendues sont exactes, et l'égalité de
//! flottants est voulue : l'épreuve refuse le moindre écart.

#![expect(clippy::float_cmp, reason = "chaque abscisse attendue est exacte")]

use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Une scène qui va de zéro à `end`.
fn upto(end: Timecode) -> Extent {
    Extent {
        start: Timecode::ZERO,
        end,
    }
}

/// Le bord gauche de la vue, lu par ce qu'elle montre.
fn left(view: &Viewport) -> Result<Timecode, Box<dyn StdError>> {
    Ok(view.visible(1_000).ok_or("rien de visible")?.start())
}

/// La vue après `count` crans dans la direction de `step`, pointeur au
/// bord gauche.
fn stepped(view: Viewport, step: ZoomStep, count: usize, extent: Extent) -> Viewport {
    (0..count).fold(view, |view, _| view.zoomed(step, 0, extent))
}

/// La mutation qu'il tue : un défilement compté en pixels par seconde au
/// lieu de pas par pixel, qui ferait 2,5 s de ces 40 pixels.
#[test]
fn forty_one_pixel_steps_at_forty_pixels_per_second_make_one_second() -> TestResult {
    let extent = upto(at(11, 1)?);
    let view = (0..40).fold(Viewport::default(), |view, _| view.scrolled(1, extent));
    assert_eq!(left(&view)?, at(1, 1)?);
    assert_eq!(view.x_of(at(3, 1)?), 80.0);
    Ok(())
}

/// Les mutations qu'il tue : le zoom ancré au bord gauche au lieu du
/// pointeur ; un cran de l'échelle changé, y compris pour un cran qui ne
/// divise pas 640, dont le pixel tronqué fait de 3 px/s 3,0047.
#[test]
fn the_instant_under_the_pointer_stays_under_it_at_every_step() -> TestResult {
    let extent = upto(at(3_600, 1)?);
    // 1 000 s : assez loin du début pour qu'aucun cran ne ramène le bord
    // gauche à zéro, puisqu'à 1 px/s, 333 pixels font 333 s.
    let mut view = Viewport::default().scrolled(40_000, extent);
    let under = at(1_000, 1)?.checked_add(at(333, 40)?)?;
    let second_after = under.checked_add(at(1, 1)?)?;
    let mut scales = Vec::new();
    let steps = [[ZoomStep::Out; 5].as_slice(), &[ZoomStep::In; 9]].concat();
    for step in steps {
        view = view.zoomed(step, 333, extent);
        assert_eq!(view.x_of(under), 333.0, "{view:?}");
        scales.push(view.x_of(second_after) - 333.0);
    }
    assert_eq!(
        scales,
        [
            20.0, 10.0, 5.0, 2.0, 1.0, 2.0, 5.0, 10.0, 20.0, 40.0, 80.0, 160.0, 320.0, 640.0
        ]
    );
    Ok(())
}

/// La mutation qu'il tue : le bord gauche retenu à la fin seulement, qui
/// le laisse passer avant zéro. La dernière assertion tue une abscisse
/// prise en valeur absolue.
#[test]
fn the_left_edge_never_goes_before_zero() -> TestResult {
    let extent = upto(at(11, 1)?);
    assert_eq!(
        left(&Viewport::default().scrolled(-1, extent))?,
        Timecode::ZERO
    );
    // L'instant sous le pointeur, 5 s à 200 pixels, voudrait à 20 px/s un
    // bord gauche à -5 s.
    let zoomed = Viewport::default().zoomed(ZoomStep::Out, 200, extent);
    assert_eq!(left(&zoomed)?, Timecode::ZERO);
    assert_eq!(zoomed.x_of(at(5, 1)?), 100.0);
    assert_eq!(Viewport::default().x_of(at(-1, 2)?), -20.0);
    Ok(())
}

/// Les mutations qu'il tue : le bord gauche retenu à zéro seulement, qui
/// le laisse filer au-delà de la fin ; la fin arrondie au pas supérieur,
/// qui le pose après elle.
#[test]
fn the_left_edge_stops_on_the_last_grid_step_of_the_timeline() -> TestResult {
    // 11 s et une trame à 25 i/s : 7 065,6 pas de 1/640 s.
    let extent = upto(at(276, 25)?);
    let view = Viewport::default().scrolled(1_000_000, extent);
    assert_eq!(left(&view)?, at(7_065, 640)?);
    let zoomed = view.zoomed(ZoomStep::In, 999, extent);
    assert_eq!(left(&zoomed)?, at(7_065, 640)?);
    Ok(())
}

/// La mutation qu'il tue : une fin d'avant le début prise telle quelle,
/// qui donnerait à `clamp` une borne haute sous la basse, donc une panique.
#[test]
fn an_empty_timeline_does_not_scroll() -> TestResult {
    for extent in [upto(Timecode::ZERO), upto(at(-1, 1)?)] {
        let view = Viewport::default()
            .scrolled(500, extent)
            .zoomed(ZoomStep::In, 500, extent);
        assert_eq!(left(&view)?, Timecode::ZERO, "{extent:?}");
    }
    Ok(())
}

/// La mutation qu'il tue : le bout de l'échelle qui reboucle sur l'autre
/// bout au lieu de s'y arrêter.
#[test]
fn zooming_stops_at_one_and_at_six_hundred_forty_pixels_per_second() -> TestResult {
    let extent = upto(at(3_600, 1)?);
    let closest = stepped(Viewport::default(), ZoomStep::In, 20, extent);
    assert_eq!(closest.x_of(at(1, 1)?), 640.0);
    let farthest = stepped(Viewport::default(), ZoomStep::Out, 20, extent);
    assert_eq!(farthest.x_of(at(1, 1)?), 1.0);
    Ok(())
}

/// Les mutations qu'il tue : l'instant converti en `f32` avant de
/// retrancher le bord gauche, qui le pose à 12,5 pixels ; converti en
/// `f64`, qui passe à 10^5 s et tombe à 10^12 s.
#[test]
fn a_far_instant_lands_on_its_exact_pixel() -> TestResult {
    let extent = upto(at(2_000_000_000_000, 1)?);
    let close = stepped(Viewport::default(), ZoomStep::In, 3, extent);
    // 10^5 s à 320 px/s.
    let view = close.scrolled(32_000_000, extent);
    assert_eq!(left(&view)?, at(100_000, 1)?);
    assert_eq!(view.x_of(at(2_500_001, 25)?), 12.8);
    // 10^12 s, à 1 px/s : 465 défilements de i32::MAX pixels, puis le
    // reste.
    let far = stepped(Viewport::default(), ZoomStep::Out, 5, extent);
    let far = (0..465).fold(far, |view, _| view.scrolled(i32::MAX, extent));
    let far = far.scrolled(1_420_104_145, extent);
    let far = stepped(far, ZoomStep::In, 8, extent);
    assert_eq!(left(&far)?, at(1_000_000_000_000, 1)?);
    assert_eq!(far.x_of(at(25_000_000_000_001, 25)?), 12.8);
    Ok(())
}

/// Les mutations qu'il tue : une largeur comptée en pixels par seconde au
/// lieu de pas par pixel ; une largeur nulle relevée à un pixel.
#[test]
fn the_visible_window_spans_the_width_at_the_scale() -> TestResult {
    let view = Viewport::default().scrolled(40, upto(at(11, 1)?));
    // 1 776 pixels à 40 px/s : 44,4 s.
    let window = view.visible(1_776).ok_or("rien de visible")?;
    assert_eq!(format!("{window:?}"), "[1/1, 227/5)");
    assert_eq!(view.visible(0), None);
    Ok(())
}

/// Un calque posé à -1/3 s, que le domaine admet, et un marqueur posé à
/// 1 200 s, au-delà de la fin du dernier clip : le bord gauche va jusqu'à
/// l'un et jusqu'à l'autre.
///
/// -1/3 s tombe entre deux pas de 1/640 s, -213,3 : le bord gauche
/// s'arrête au pas d'avant, -214, pour que le début du calque soit montré.
///
/// Les mutations qu'il tue, dans `domain/view.rs` : le bord gauche retenu
/// à zéro, comme avant ; le début arrondi au pas d'après, qui coupe le
/// calque ; la fin bornée par autre chose que l'étendue.
#[test]
fn the_left_edge_reaches_what_lies_before_zero_and_after_the_end() -> TestResult {
    let extent = Extent {
        start: at(-1, 3)?,
        end: at(1_200, 1)?,
    };
    let back = Viewport::default().scrolled(-1_000_000, extent);
    assert_eq!(left(&back)?, at(-107, 320)?);
    assert!(back.x_of(at(-1, 3)?) >= 0.0, "{back:?}");
    let forth = Viewport::default().scrolled(i32::MAX, extent);
    assert_eq!(left(&forth)?, at(1_200, 1)?);
    Ok(())
}

/// À 640 pixels par seconde, le bord gauche à 140 401 pixels, l'instant
/// 9 781 307/44 100 s tombe à 68 352 380/44 100 pixels exactement :
/// 1 549,940 589… pixels, dont le `f32` le plus proche est
/// 1 549,940 551 757 812 5. Le numérateur, au-delà de 2^24, ne s'écrit pas
/// exactement en `f32`.
///
/// La mutation qu'il tue, dans `domain/view.rs` : chaque opérande converti
/// en `f32` avant la division, qui arrondit deux fois et pose l'instant un
/// pas de `f32` plus loin, à 1 549,940 673 828 125. L'épreuve d'avant ne
/// la voit pas : ses numérateurs tiennent dans un `f32`.
#[test]
fn the_pixel_is_rounded_once_from_the_exact_quotient() -> TestResult {
    let extent = upto(at(3_600, 1)?);
    let closest = stepped(Viewport::default(), ZoomStep::In, 4, extent);
    let view = closest.scrolled(140_401, extent);
    // Le `f32` qui s'écrit 1 549,940 6, et vaut 1 549,940 551 757 812 5 ;
    // celui d'après s'écrit 1 549,940 7.
    assert_eq!(view.x_of(at(9_781_307, 44_100)?), 1_549.940_6);
    Ok(())
}

/// 12 pixels à 40 pixels par seconde font 3/10 s, dans un sens ou dans
/// l'autre, et 3/20 s à 80 ; à 640, un pixel fait un pas de 1/640 s. La vue
/// défilée d'une seconde, l'instant à 12 pixels de son bord est 13/10 s,
/// celui à 40 pixels avant lui est zéro ; et l'abscisse de chacun est
/// celle d'où il vient.
///
/// Les mutations qu'il tue, dans `domain/view.rs` : des pixels comptés en
/// pixels par seconde au lieu de pas par pixel, qui font de 12 pixels
/// 3/4 s ; l'instant sous le pointeur pris depuis zéro au lieu du bord
/// gauche ; le signe d'un écart perdu.
#[test]
fn pixels_become_exact_time_on_the_grid() -> TestResult {
    let extent = upto(at(3_600, 1)?);
    let view = Viewport::default();
    assert_eq!(view.span_of(12), at(3, 10)?);
    assert_eq!(view.span_of(-12), at(-3, 10)?);
    let closer = view.zoomed(ZoomStep::In, 0, extent);
    assert_eq!(closer.span_of(12), at(3, 20)?);
    let closest = stepped(view, ZoomStep::In, 9, extent);
    assert_eq!(closest.span_of(1), at(1, 640)?);
    let scrolled = view.scrolled(40, extent);
    assert_eq!(scrolled.time_at(12), Some(at(13, 10)?));
    assert_eq!(scrolled.time_at(-40), Some(Timecode::ZERO));
    for (x, abscissa) in [(-40, -40.0), (0, 0.0), (12, 12.0), (333, 333.0)] {
        let instant = scrolled.time_at(x).ok_or("aucun instant")?;
        assert_eq!(scrolled.x_of(instant), abscissa, "{x} px");
    }
    Ok(())
}
