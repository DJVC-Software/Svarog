//! Ce que la [`FitPolicy`] décide pour un rapport de durées, et le rapport
//! lui-même. Du code pur, sans processus.
//!
//! Le rapport se calcule à la milliseconde. Les deux durées sont
//! rationnelles, mais leur quotient exact peut ne pas tenir dans un
//! [`Ratio`] — une durée de ffprobe à la microseconde sur un segment à la
//! microseconde déborde le dénominateur — et il n'a pas à être exact : la
//! sortie est coupée ou complétée à l'échantillon près par ffmpeg, le
//! rapport ne sert qu'à choisir le filtre et à lui donner sa vitesse, et
//! une demi-milliseconde sur deux secondes déplace la fin de la parole de
//! moins d'une milliseconde.

use std::num::NonZeroU32;

use svarog_timeline::{Ratio, Timecode};

use crate::error::Error;
use crate::fit::FitPolicy;

/// La milliseconde : la base du rapport des durées.
const MILLISECOND: NonZeroU32 = match NonZeroU32::new(1_000) {
    Some(den) => den,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Ce que la politique décide pour un rapport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Plan {
    /// Rien n'est écrit.
    Overflow,
    /// Le fichier s'écrit : accéléré par `stretch`, ou tel quel quand il
    /// n'y en a pas, puis complété de silence jusqu'au segment.
    Fit {
        /// Le filtre qui accélère ; `None` quand la synthèse tient déjà.
        stretch: Option<StretchFilter>,
    },
}

/// Le filtre ffmpeg qui accélère la voix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StretchFilter {
    /// `atempo` : rééchantillonnage WSOLA, dans toutes les constructions.
    Atempo,
    /// `rubberband` : vocodeur de phase, quand la construction l'a.
    Rubberband,
}

/// La décision de `policy` pour `ratio`, sachant si `rubberband` est là.
pub(super) fn decide(policy: &FitPolicy, ratio: Ratio, has_rubberband: bool) -> Plan {
    if at_most(ratio, Ratio::default()) {
        return Plan::Fit { stretch: None };
    }
    if at_most(ratio, policy.atempo_max) {
        return Plan::Fit {
            stretch: Some(StretchFilter::Atempo),
        };
    }
    if at_most(ratio, policy.rubberband_max) {
        let filter = if has_rubberband {
            StretchFilter::Rubberband
        } else {
            StretchFilter::Atempo
        };
        return Plan::Fit {
            stretch: Some(filter),
        };
    }
    Plan::Overflow
}

/// `measured / target` à la milliseconde.
///
/// # Errors
///
/// [`Error::RatioOutOfBounds`] si `target` s'arrondit à zéro ou si l'une
/// des deux durées ne se compte pas en millisecondes dans les bornes du
/// [`Ratio`].
pub(super) fn ratio_of(measured: Timecode, target: Timecode) -> Result<Ratio, Error> {
    let out_of_bounds = || Error::RatioOutOfBounds { measured, target };
    let measured_ms = measured
        .rescale_round(MILLISECOND)
        .map_err(|_| out_of_bounds())?
        .num();
    let target_ms = target
        .rescale_round(MILLISECOND)
        .map_err(|_| out_of_bounds())?
        .num();
    let den = u32::try_from(target_ms).map_err(|_| out_of_bounds())?;
    Ratio::new(measured_ms, den).map_err(|_| out_of_bounds())
}

// `left ≤ right`, en produits en croix : un `Ratio` n'est pas ordonné, et
// les deux tiennent en `i64 / u32`, loin des bornes de `i128`.
fn at_most(left: Ratio, right: Ratio) -> bool {
    i128::from(left.num()) * i128::from(right.den().get())
        <= i128::from(right.num()) * i128::from(left.den().get())
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn ratio(num: i64, den: u32) -> Result<Ratio, Box<dyn StdError>> {
        Ok(Ratio::new(num, den)?)
    }

    const PAD: Plan = Plan::Fit { stretch: None };
    const ATEMPO: Plan = Plan::Fit {
        stretch: Some(StretchFilter::Atempo),
    };
    const RUBBERBAND: Plan = Plan::Fit {
        stretch: Some(StretchFilter::Rubberband),
    };

    #[test]
    fn the_default_policy_pads_up_to_one_then_atempo_to_ten_percent() -> TestResult {
        let policy = FitPolicy::default();
        assert_eq!(decide(&policy, ratio(9, 10)?, true), PAD);
        assert_eq!(decide(&policy, Ratio::default(), true), PAD);
        assert_eq!(decide(&policy, ratio(101, 100)?, true), ATEMPO);
        assert_eq!(
            decide(&policy, ratio(11, 10)?, true),
            ATEMPO,
            "borne comprise"
        );
        Ok(())
    }

    #[test]
    fn beyond_ten_percent_rubberband_is_taken_when_available_else_atempo() -> TestResult {
        let policy = FitPolicy::default();
        assert_eq!(decide(&policy, ratio(111, 100)?, true), RUBBERBAND);
        assert_eq!(decide(&policy, ratio(111, 100)?, false), ATEMPO);
        assert_eq!(
            decide(&policy, ratio(5, 4)?, true),
            RUBBERBAND,
            "borne comprise"
        );
        assert_eq!(decide(&policy, ratio(5, 4)?, false), ATEMPO);
        Ok(())
    }

    #[test]
    fn beyond_a_quarter_the_policy_overflows_whatever_the_filters() -> TestResult {
        let policy = FitPolicy::default();
        assert_eq!(decide(&policy, ratio(126, 100)?, true), Plan::Overflow);
        assert_eq!(decide(&policy, ratio(7, 5)?, false), Plan::Overflow);
        Ok(())
    }

    #[test]
    fn a_custom_policy_moves_both_bounds() -> TestResult {
        let policy = FitPolicy {
            atempo_max: ratio(1, 1)?,
            rubberband_max: ratio(2, 1)?,
        };
        assert_eq!(decide(&policy, ratio(101, 100)?, true), RUBBERBAND);
        assert_eq!(decide(&policy, ratio(2, 1)?, false), ATEMPO);
        assert_eq!(decide(&policy, ratio(201, 100)?, true), Plan::Overflow);
        Ok(())
    }

    #[test]
    fn the_ratio_is_the_quotient_of_the_durations_at_the_millisecond() -> TestResult {
        let two = Timecode::new(2, 1)?;
        assert_eq!(ratio_of(Timecode::new(11, 5)?, two)?, ratio(11, 10)?);
        assert_eq!(ratio_of(Timecode::new(14, 5)?, two)?, ratio(7, 5)?);
        assert_eq!(ratio_of(Timecode::new(9, 5)?, two)?, ratio(9, 10)?);
        // 2,2004 s se compte 2 200 ms : le rapport reste 11/10.
        assert_eq!(
            ratio_of(Timecode::new(22_004, 10_000)?, two)?,
            ratio(11, 10)?
        );
        // Ce que le quotient exact ne pourrait pas donner : 12,345678 s de
        // segment, une durée à la microseconde.
        let fine = ratio_of(
            Timecode::new(13_580_246, 1_000_000)?,
            Timecode::new(12_345_678, 1_000_000)?,
        )?;
        assert_eq!(fine, ratio(13_580, 12_346)?);
        Ok(())
    }

    #[test]
    fn a_target_under_half_a_millisecond_gives_no_ratio() -> TestResult {
        let measured = Timecode::new(11, 5)?;
        let target = Timecode::new(4, 10_000)?;
        assert_eq!(
            ratio_of(measured, target),
            Err(Error::RatioOutOfBounds { measured, target })
        );
        Ok(())
    }
}
