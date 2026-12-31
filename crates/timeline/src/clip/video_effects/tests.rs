//! Les effets de l'image d'un clip, lus, écrits, coupés et recalés.

use super::*;
use crate::animated::{Ease, Keyframe, Keys};
use crate::level::Level;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Un flou qui monte de 0 à 100 entre 0 et 2 s du clip.
fn rising() -> Result<Amount, Box<dyn std::error::Error>> {
    let key = |at, value| -> Result<Keyframe<0, 100>, Box<dyn std::error::Error>> {
        Ok(Keyframe {
            at: Timecode::new(at, 1)?,
            value: Level::new(value)?,
            ease: Ease::Linear,
        })
    };
    Ok(Animated::Keyed {
        keys: Keys::new(vec![key(0, 0)?, key(2, 100)?])?,
    })
}

#[test]
fn neutral_effects_are_written_as_nothing() -> TestResult {
    assert_eq!(serde_json::to_string(&VideoEffects::NEUTRAL)?, "{}");
    let read: VideoEffects = serde_json::from_str("{}")?;
    assert!(read.is_neutral());
    Ok(())
}

#[test]
fn a_lut_at_full_strength_is_written_as_its_path() -> TestResult {
    let look = VideoEffects {
        lut: Some(Lut::full("a.cube".to_owned())),
        ..VideoEffects::NEUTRAL
    };
    let written = serde_json::to_string(&look)?;
    assert_eq!(written, r#"{"lut":{"path":"a.cube"}}"#);
    assert_eq!(serde_json::from_str::<VideoEffects>(&written)?, look);
    Ok(())
}

#[test]
fn effects_beyond_their_bounds_or_unknown_are_refused_by_the_reader() {
    for text in [
        r#"{"blur": 101}"#,
        r#"{"grain": -1}"#,
        r#"{"lut": {"path": "a.cube", "strength": 101}}"#,
        r#"{"lut": {}}"#,
        r#"{"glow": 10}"#,
    ] {
        assert!(
            serde_json::from_str::<VideoEffects>(text).is_err(),
            "{text}"
        );
    }
}

#[test]
fn a_split_gives_each_half_a_key_at_the_cut() -> TestResult {
    let look = VideoEffects {
        blur: rising()?,
        ..VideoEffects::NEUTRAL
    };
    let (left, right) = look.split(Timecode::new(1, 1)?)?;
    assert_eq!(left.blur.at(Timecode::new(1, 1)?)?.value(), 50);
    assert_eq!(right.blur.at(Timecode::ZERO)?.value(), 50);
    assert_eq!(right.blur.at(Timecode::new(1, 1)?)?.value(), 100);
    Ok(())
}

#[test]
fn retimed_effects_move_the_lut_strength_keys_too() -> TestResult {
    let look = VideoEffects {
        lut: Some(Lut {
            path: "a.cube".to_owned(),
            strength: rising()?,
        }),
        ..VideoEffects::NEUTRAL
    };
    let later = look.retimed(&|at| at.checked_add(Timecode::new(1, 1)?))?;
    let strength = later.lut.map(|lut| lut.strength).ok_or("lut perdue")?;
    assert_eq!(strength.at(Timecode::new(2, 1)?)?.value(), 50);
    Ok(())
}

#[test]
fn a_split_mask_keeps_its_shape_and_cuts_its_keys() -> TestResult {
    let look = VideoEffects {
        mask: Some(Mask {
            invert: true,
            x: rising()?,
            ..Mask::centered(Shape::Ellipse)
        }),
        key: Some(Key::of("#00ff00".parse()?)),
        ..VideoEffects::NEUTRAL
    };
    let (_, right) = look.split(Timecode::new(1, 1)?)?;
    assert_eq!(right.key, look.key);
    let mask = right.mask.ok_or("masque perdu")?;
    assert!(mask.invert);
    assert_eq!(mask.x.at(Timecode::ZERO)?.value(), 50);
    Ok(())
}
