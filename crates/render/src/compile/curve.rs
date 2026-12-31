//! Un réglage animé par des images clés (SV-422), écrit en expression
//! ffmpeg du temps.
//!
//! ffmpeg calcule l'expression à chaque trame, à l'instant de la trame :
//! la valeur ne se précalcule pas ici, et aucun flottant ne sort de Rust.
//! Les instants s'écrivent en fractions `num/den`, exactes, que
//! l'évaluateur de ffmpeg divise lui-même. La courbe est celle du domaine
//! (`Animated::at`) : constante avant la première image clé et après la
//! dernière, linéaire ou en `3p² − 2p³` entre deux.
//!
//! ```text
//! if(lt(C,a0),v0,if(lt(C,a1),v0+(v1-v0)*P,v1))   P = (C-a0)/(a1-a0)
//! ```
//!
//! `C` est l'instant du clip : le temps de la branche (`t` pour la
//! plupart des filtres, `T` pour `geq`) plus celui où la branche commence
//! dans le clip.

use svarog_timeline::{Animated, Ease, Keyframe, Timecode};

/// L'instant du clip, dans la variable de temps `var` d'un filtre, pour
/// une branche qui commence à `origin` dans le clip.
pub(super) fn clock(var: &str, origin: Timecode) -> String {
    if origin.num() == 0 {
        return var.to_owned();
    }
    format!("({var}+{})", fraction(origin))
}

/// L'expression de `animated` à l'instant `clock` du clip.
pub(super) fn curve<const MIN: i32, const MAX: i32>(
    animated: &Animated<MIN, MAX>,
    clock: &str,
) -> String {
    let keys = animated.keys();
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return animated
            .fixed()
            .map_or_else(String::new, |value| value.value().to_string());
    };
    let mut tail = last.value.value().to_string();
    for pair in keys.windows(2).rev() {
        let segment = segment(&pair[0], &pair[1], clock);
        tail = format!("if(lt({clock},{}),{segment},{tail})", fraction(pair[1].at));
    }
    if keys.len() == 1 {
        return tail;
    }
    format!(
        "if(lt({clock},{}),{},{tail})",
        fraction(first.at),
        first.value.value()
    )
}

/// La valeur de `from` à `to`, à l'instant `clock` qui est entre les deux.
fn segment<const MIN: i32, const MAX: i32>(
    from: &Keyframe<MIN, MAX>,
    to: &Keyframe<MIN, MAX>,
    clock: &str,
) -> String {
    let (start, end) = (from.value.value(), to.value.value());
    let progress = format!(
        "({clock}-{at})/({next}-{at})",
        at = fraction(from.at),
        next = fraction(to.at)
    );
    let shaped = match from.ease {
        Ease::Linear => format!("({progress})"),
        Ease::Ease => format!("st(0,{progress})*ld(0)*(3-2*ld(0))"),
    };
    format!("{start}+({})*{shaped}", end - start)
}

/// Un instant en fraction exacte, entre parenthèses s'il est négatif.
fn fraction(at: Timecode) -> String {
    if at.num() < 0 {
        format!("({}/{})", at.num(), at.den())
    } else {
        format!("{}/{}", at.num(), at.den())
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{Keys, Level};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn fade(ease: Ease) -> Result<Animated<0, 100>, Box<dyn std::error::Error>> {
        let key = |at, value| -> Result<Keyframe<0, 100>, Box<dyn std::error::Error>> {
            Ok(Keyframe {
                at: Timecode::new(at, 2)?,
                value: Level::new(value)?,
                ease,
            })
        };
        Ok(Animated::Keyed {
            keys: Keys::new(vec![key(1, 0)?, key(4, 100)?])?,
        })
    }

    #[test]
    fn a_fixed_value_is_its_integer() -> TestResult {
        assert_eq!(
            curve(&Animated::<0, 100>::Fixed(Level::new(40)?), "t"),
            "40"
        );
        Ok(())
    }

    #[test]
    fn two_linear_keys_hold_then_ramp_then_hold() -> TestResult {
        assert_eq!(
            curve(&fade(Ease::Linear)?, "t"),
            "if(lt(t,1/2),0,if(lt(t,2/1),0+(100)*((t-1/2)/(2/1-1/2)),100))"
        );
        Ok(())
    }

    #[test]
    fn an_eased_segment_shapes_its_progress() -> TestResult {
        let written = curve(&fade(Ease::Ease)?, "T");
        assert!(
            written.contains("st(0,(T-1/2)/(2/1-1/2))*ld(0)*(3-2*ld(0))"),
            "{written}"
        );
        Ok(())
    }

    #[test]
    fn the_clock_adds_where_the_branch_starts_in_the_clip() -> TestResult {
        assert_eq!(clock("t", Timecode::ZERO), "t");
        assert_eq!(clock("t", Timecode::new(3, 2)?), "(t+3/2)");
        Ok(())
    }
}
