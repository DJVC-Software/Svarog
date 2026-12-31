//! La vitesse d'un clip telle que l'inspecteur la montre et la lit
//! (SV-364), et la durée de ses fondus, dans les mêmes formes (SV-391).
//!
//! **Exacte dans les deux sens.** Le serveur tient une vitesse en
//! rationnel, et une vitesse qu'on ne pourrait relire telle quelle
//! changerait la durée du clip sans qu'on l'ait demandé : `1/3` ne se
//! montre pas `0,333`. Elle se montre donc en décimal quand il est exact
//! en trois chiffres après la virgule au plus, `0,5` ou `1,25`, et en
//! fraction sinon ; elle se lit des deux formes, et d'un entier.
//!
//! **La virgule comme le point.** Le poste parle français, mais un nombre
//! collé d'ailleurs porte un point : les deux se lisent.

use svarog_timeline::{Ratio, Timecode};

/// Le plus de chiffres après la virgule qu'un décimal montré porte.
const PLACES: u32 = 3;

/// Le plus de chiffres après la virgule qu'un décimal tapé peut porter :
/// au-delà, son dénominateur ne tiendrait plus en `u32`.
const TYPED_PLACES: u32 = 9;

/// `speed` à l'écran : `2`, `0,5`, ou `1/3`.
#[must_use]
pub fn shown(speed: Ratio) -> String {
    let (num, den) = (speed.num(), i64::from(speed.den().get()));
    if den == 1 {
        return num.to_string();
    }
    let scale = 10_i64.pow(PLACES);
    let thousandths = (scale % den == 0)
        .then(|| num.checked_mul(scale / den))
        .flatten();
    let Some(thousandths) = thousandths else {
        return format!("{num}/{den}");
    };
    let fraction = format!("{:03}", thousandths % scale);
    format!("{},{}", thousandths / scale, fraction.trim_end_matches('0'))
}

/// La vitesse que `typed` écrit, en entier, en décimal à la virgule ou au
/// point, ou en fraction `num/den` ; `None` si elle ne s'écrit dans aucune
/// de ces formes ou n'est pas un rapport admis, négative par exemple.
#[must_use]
pub fn read(typed: &str) -> Option<Ratio> {
    let typed = typed.trim();
    if let Some((num, den)) = typed.split_once('/') {
        return Ratio::new(
            digits(num.trim())?,
            u32::try_from(digits(den.trim())?).ok()?,
        )
        .ok();
    }
    let (whole, fraction) = typed.split_once([',', '.']).unwrap_or((typed, ""));
    let places = u32::try_from(fraction.len()).ok()?;
    if places > TYPED_PLACES || (whole.is_empty() && fraction.is_empty()) {
        return None;
    }
    let den = 10_i64.pow(places);
    let whole = if whole.is_empty() { 0 } else { digits(whole)? };
    let fraction = if fraction.is_empty() {
        0
    } else {
        digits(fraction)?
    };
    let num = whole.checked_mul(den)?.checked_add(fraction)?;
    Ratio::new(num, u32::try_from(den).ok()?).ok()
}

/// Une durée en secondes à l'écran, sous la forme d'une vitesse : `0,5`,
/// `2`, ou `1/3` (SV-391). Une durée négative, qu'aucun fondu ne porte,
/// se montre vide.
#[must_use]
pub fn shown_seconds(time: Timecode) -> String {
    Ratio::new(time.num(), time.den().get())
        .map(shown)
        .unwrap_or_default()
}

/// La durée en secondes que `typed` écrit, dans les formes d'une vitesse ;
/// `None` comme [`read`].
#[must_use]
pub fn read_seconds(typed: &str) -> Option<Timecode> {
    let seconds = read(typed)?;
    Timecode::new(seconds.num(), seconds.den().get()).ok()
}

/// Un entier positif écrit en chiffres seuls : ni signe, ni espace.
fn digits(text: &str) -> Option<i64> {
    let plain = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    plain.then(|| text.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use svarog_timeline::Ratio;

    use super::{read, shown};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_whole_or_three_place_speed_shows_in_decimal_and_any_other_as_a_fraction() -> TestResult {
        let shows = |num, den| Ok::<_, svarog_timeline::Error>(shown(Ratio::new(num, den)?));
        assert_eq!(shows(2, 1)?, "2");
        assert_eq!(shows(1, 2)?, "0,5");
        assert_eq!(shows(5, 4)?, "1,25");
        assert_eq!(shows(1, 8)?, "0,125");
        assert_eq!(shows(1, 3)?, "1/3");
        Ok(())
    }

    #[test]
    fn a_speed_reads_from_a_whole_a_decimal_at_the_comma_or_the_point_and_a_fraction() -> TestResult
    {
        assert_eq!(read("2"), Some(Ratio::new(2, 1)?));
        assert_eq!(read("0,5"), Some(Ratio::new(1, 2)?));
        assert_eq!(read(" 1.25 "), Some(Ratio::new(5, 4)?));
        assert_eq!(read(",5"), Some(Ratio::new(1, 2)?));
        assert_eq!(read("1/3"), Some(Ratio::new(1, 3)?));
        assert_eq!(read("2 / 4"), Some(Ratio::new(1, 2)?));
        Ok(())
    }

    #[test]
    fn a_speed_that_is_no_number_negative_or_over_nine_places_reads_nothing() {
        for typed in [
            "",
            "vite",
            "-1",
            "1/0",
            "1/-2",
            "1,2,3",
            ",",
            "0,1234567891",
            "x2",
        ] {
            assert_eq!(read(typed), None, "« {typed} »");
        }
    }

    #[test]
    fn every_shown_speed_reads_back_the_same() -> TestResult {
        for (num, den) in [(2, 1), (1, 2), (5, 4), (1, 3), (7, 1000), (1001, 1000)] {
            let speed = Ratio::new(num, den)?;
            assert_eq!(read(&shown(speed)), Some(speed));
        }
        Ok(())
    }

    #[test]
    fn a_fade_duration_shows_and_reads_back_in_seconds() -> TestResult {
        let half = svarog_timeline::Timecode::new(1, 2)?;
        assert_eq!(super::shown_seconds(half), "0,5");
        assert_eq!(super::read_seconds("0,5"), Some(half));
        assert_eq!(
            super::read_seconds("0"),
            Some(svarog_timeline::Timecode::ZERO)
        );
        assert_eq!(super::read_seconds("-1"), None);
        Ok(())
    }
}
