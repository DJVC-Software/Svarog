//! Le paquet « Étalonnage » (SV-540), rendu par un vrai ffmpeg et lu au
//! pixel.
//!
//! Le manifeste est celui que le dépôt livre, jugé comme au chargement
//! d'une extension, puis chaque effet est posé sur une mire de plages —
//! noir, trois gris, blanc, un brun terne — et doit changer l'image dans
//! le sens que son nom promet : une roue tirée vers le bleu bleuit les
//! ombres, une température basse réchauffe, un contraste en S écarte les
//! gris, etc. Les seuils sont des écarts nets, pas les valeurs que les
//! formules du manifeste donnent : une formule retouchée qui garde le
//! sens passe, une formule qui l'inverse ou ne fait plus rien tombe.

// Les mesures se disent au lecteur du journal.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;

mod common;
mod grading_package {
    pub mod shot;
}

use grading_package::shot::{Patches, effects, graded};

type TestResult = Result<(), Box<dyn StdError>>;

const BLACK: usize = 0;
const DARK: usize = 1;
const MID: usize = 2;
const LIGHT: usize = 3;
const WHITE: usize = 4;
const MUTED: usize = 5;

/// Les plages sous l'effet `effect` réglé par `values`, et sans effet ;
/// `None` sans ffmpeg.
fn both(
    name: &str,
    effect: &str,
    values: &[(&str, i32)],
) -> Result<Option<(Patches, Patches)>, Box<dyn StdError>> {
    let Some(plain) = graded(&format!("{name}-nu"), None)? else {
        return Ok(None);
    };
    let Some(after) = graded(name, Some((effect, values)))? else {
        return Ok(None);
    };
    Ok(Some((plain, after)))
}

/// `a − b`, signé.
fn minus(a: u8, b: u8) -> i32 {
    i32::from(a) - i32::from(b)
}

/// La moyenne des trois composantes.
fn light([r, g, b]: [u8; 3]) -> i32 {
    (i32::from(r) + i32::from(g) + i32::from(b)) / 3
}

/// L'écart entre la plus forte composante et la plus faible.
fn spread(rgb: [u8; 3]) -> i32 {
    let (high, low) = (rgb.iter().max(), rgb.iter().min());
    minus(*high.unwrap_or(&0), *low.unwrap_or(&0))
}

#[test]
fn the_package_brings_seven_effects_of_admitted_filters() -> TestResult {
    let ids: Vec<String> = effects()?.iter().map(|e| e.id.to_string()).collect();
    let expected = [
        "wheels",
        "temperature",
        "curves",
        "vibrance",
        "teal-orange",
        "warm-film",
        "cold-night",
    ];
    assert_eq!(ids, expected);
    Ok(())
}

#[test]
fn wheels_at_their_defaults_leave_the_picture_alone() -> TestResult {
    let Some((plain, after)) = both("roues-neutres", "wheels", &[])? else {
        return Ok(());
    };
    for (index, (a, b)) in plain.iter().zip(&after).enumerate() {
        for (x, y) in a.iter().zip(b) {
            assert!(minus(*x, *y).abs() <= 2, "plage {index} : {a:?} → {b:?}");
        }
    }
    Ok(())
}

#[test]
fn a_blue_lift_tints_the_shadows_and_spares_the_white() -> TestResult {
    let values = [("lift", 100), ("lift_hue", 240)];
    let Some((plain, after)) = both("lift-bleu", "wheels", &values)? else {
        return Ok(());
    };
    let [r, _, b] = after[DARK];
    assert!(minus(b, r) > 30, "ombres bleuies : {:?}", after[DARK]);
    assert_eq!(after[WHITE], plain[WHITE], "le blanc reste blanc");
    Ok(())
}

#[test]
fn a_green_gamma_tints_the_midtones_and_spares_black_and_white() -> TestResult {
    let values = [("gamma", 100), ("gamma_hue", 120)];
    let Some((plain, after)) = both("gamma-vert", "wheels", &values)? else {
        return Ok(());
    };
    let [r, g, b] = after[MID];
    assert!(
        minus(g, r) > 30 && minus(g, b) > 30,
        "tons moyens verdis : {:?}",
        after[MID]
    );
    assert_eq!(after[BLACK], plain[BLACK], "le noir reste noir");
    assert_eq!(after[WHITE], plain[WHITE], "le blanc reste blanc");
    Ok(())
}

#[test]
fn a_warm_gain_makes_red_stronger_than_blue_in_the_highlights() -> TestResult {
    let values = [("gain", 100), ("gain_hue", 30)];
    let Some((plain, after)) = both("gain-chaud", "wheels", &values)? else {
        return Ok(());
    };
    let [r, _, b] = after[LIGHT];
    assert!(
        minus(r, b) > 60,
        "hautes lumières chaudes : {:?}",
        after[LIGHT]
    );
    assert_eq!(after[BLACK], plain[BLACK], "le noir reste noir");
    Ok(())
}

#[test]
fn a_low_temperature_warms_and_a_high_one_cools() -> TestResult {
    let Some((_, warm)) = both("chaud", "temperature", &[("kelvin", 3000)])? else {
        return Ok(());
    };
    let Some((_, cold)) = both("froid", "temperature", &[("kelvin", 10_000)])? else {
        return Ok(());
    };
    let ([wr, _, wb], [cr, _, cb]) = (warm[MID], cold[MID]);
    assert!(minus(wr, wb) > 40, "3 000 K réchauffe : {:?}", warm[MID]);
    assert!(minus(cb, cr) > 15, "10 000 K refroidit : {:?}", cold[MID]);
    Ok(())
}

#[test]
fn a_magenta_tint_lowers_green_and_a_green_one_raises_it() -> TestResult {
    let Some((_, magenta)) = both("magenta", "temperature", &[("tint", 100)])? else {
        return Ok(());
    };
    let Some((_, green)) = both("vert", "temperature", &[("tint", -100)])? else {
        return Ok(());
    };
    let ([mr, mg, mb], [gr, gg, gb]) = (magenta[MID], green[MID]);
    assert!(
        minus(mr, mg) > 15 && minus(mb, mg) > 15,
        "magenta : {magenta:?}"
    );
    assert!(minus(gg, gr) > 15 && minus(gg, gb) > 15, "vert : {green:?}");
    Ok(())
}

#[test]
fn an_s_curve_darkens_the_shadows_and_lightens_the_highlights() -> TestResult {
    let Some((plain, after)) = both("contraste", "curves", &[("contrast", 100)])? else {
        return Ok(());
    };
    assert!(
        light(after[DARK]) < light(plain[DARK]) - 20,
        "ombres : {after:?}"
    );
    assert!(
        light(after[LIGHT]) > light(plain[LIGHT]) + 20,
        "lumières : {after:?}"
    );
    assert!(
        (light(after[MID]) - light(plain[MID])).abs() <= 3,
        "le milieu tient"
    );
    Ok(())
}

#[test]
fn lifted_blacks_raise_black_and_pressed_whites_lower_white() -> TestResult {
    let lifted = [("contrast", 0), ("black", 100)];
    let Some((plain, raised)) = both("noirs", "curves", &lifted)? else {
        return Ok(());
    };
    let pressed = [("contrast", 0), ("white", 100)];
    let Some((_, lowered)) = both("blancs", "curves", &pressed)? else {
        return Ok(());
    };
    assert!(
        light(raised[BLACK]) > light(plain[BLACK]) + 40,
        "noir : {raised:?}"
    );
    assert!(
        light(lowered[WHITE]) < light(plain[WHITE]) - 40,
        "blanc : {lowered:?}"
    );
    Ok(())
}

#[test]
fn vibrance_saturates_a_dull_colour_and_its_opposite_dulls_it() -> TestResult {
    let Some((plain, more)) = both("vibrance", "vibrance", &[("amount", 100)])? else {
        return Ok(());
    };
    let Some((_, less)) = both("vibrance-moins", "vibrance", &[("amount", -100)])? else {
        return Ok(());
    };
    assert!(spread(more[MUTED]) > spread(plain[MUTED]) + 20, "{more:?}");
    assert!(spread(less[MUTED]) < spread(plain[MUTED]) - 20, "{less:?}");
    assert!(
        spread(more[MID]) <= 2,
        "un gris reste gris : {:?}",
        more[MID]
    );
    Ok(())
}

#[test]
fn teal_and_orange_cools_the_shadows_and_warms_the_highlights() -> TestResult {
    let Some((_, after)) = both("teal-orange", "teal-orange", &[])? else {
        return Ok(());
    };
    let ([dr, _, db], [lr, _, lb]) = (after[DARK], after[LIGHT]);
    assert!(minus(db, dr) > 30, "ombres bleu-vert : {:?}", after[DARK]);
    assert!(minus(lr, lb) > 30, "lumières orangées : {:?}", after[LIGHT]);
    Ok(())
}

#[test]
fn warm_film_warms_the_greys_and_fades_the_black() -> TestResult {
    let Some((plain, after)) = both("film-chaud", "warm-film", &[])? else {
        return Ok(());
    };
    let [r, _, b] = after[MID];
    assert!(minus(r, b) > 15, "gris réchauffé : {:?}", after[MID]);
    assert!(
        light(after[BLACK]) > light(plain[BLACK]) + 5,
        "noir voilé : {after:?}"
    );
    Ok(())
}

#[test]
fn cold_night_cools_and_darkens_the_greys() -> TestResult {
    let Some((plain, after)) = both("nuit-froide", "cold-night", &[])? else {
        return Ok(());
    };
    let [r, _, b] = after[MID];
    assert!(minus(b, r) > 10, "gris refroidi : {:?}", after[MID]);
    assert!(
        light(after[MID]) < light(plain[MID]) - 25,
        "assombri : {after:?}"
    );
    Ok(())
}
