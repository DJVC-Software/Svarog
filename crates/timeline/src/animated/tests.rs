use super::*;
use crate::error::Error;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn at(num: i64, den: u32) -> Result<Timecode, Error> {
    Timecode::new(num, den)
}

/// Une image clé à `seconds` s, valeur `value`.
fn key(
    seconds: i64,
    value: i32,
    ease: Ease,
) -> Result<Keyframe<0, 100>, Box<dyn std::error::Error>> {
    Ok(Keyframe {
        at: at(seconds, 1)?,
        value: Level::new(value)?,
        ease,
    })
}

/// De 0 à 100 entre 2 s et 6 s, puis retour à 40 à 10 s.
fn rise(ease: Ease) -> Result<Animated<0, 100>, Box<dyn std::error::Error>> {
    let keys = vec![key(2, 0, ease)?, key(6, 100, ease)?, key(10, 40, ease)?];
    Ok(Animated::Keyed {
        keys: Keys::new(keys)?,
    })
}

fn value(animated: &Animated<0, 100>, offset: Timecode) -> Result<i32, Error> {
    animated.at(offset).map(Level::value)
}

#[test]
fn a_linear_value_goes_straight_from_key_to_key() -> TestResult {
    let rise = rise(Ease::Linear)?;
    assert_eq!(value(&rise, at(3, 1)?)?, 25);
    assert_eq!(value(&rise, at(4, 1)?)?, 50);
    assert_eq!(value(&rise, at(8, 1)?)?, 70, "100 → 40, à mi-chemin");
    assert_eq!(value(&rise, at(6, 1)?)?, 100, "sur l'image clé, sa valeur");
    Ok(())
}

#[test]
fn an_eased_value_is_slow_at_both_ends_and_crosses_the_middle_on_time() -> TestResult {
    let rise = rise(Ease::Ease)?;
    assert_eq!(value(&rise, at(4, 1)?)?, 50, "le milieu reste le milieu");
    // Au quart, 3/16 − 2/64 = 15,625 %, arrondi à 16 ; en linéaire, 25.
    assert_eq!(value(&rise, at(3, 1)?)?, 16);
    assert_eq!(value(&rise, at(5, 1)?)?, 84);
    Ok(())
}

#[test]
fn before_the_first_key_and_after_the_last_the_value_holds() -> TestResult {
    let rise = rise(Ease::Linear)?;
    assert_eq!(value(&rise, at(-1, 1)?)?, 0);
    assert_eq!(value(&rise, at(0, 1)?)?, 0);
    assert_eq!(value(&rise, at(60, 1)?)?, 40);
    Ok(())
}

#[test]
fn a_value_between_keys_rounds_to_the_nearest_integer() -> TestResult {
    let keys = vec![key(0, 0, Ease::Linear)?, key(3, 100, Ease::Linear)?];
    let third = Animated::Keyed {
        keys: Keys::new(keys)?,
    };
    assert_eq!(value(&third, at(1, 1)?)?, 33);
    assert_eq!(value(&third, at(2, 1)?)?, 67);
    // Un instant dans une autre base que celle des images clés.
    assert_eq!(value(&third, at(72_000, 48_000)?)?, 50);
    Ok(())
}

#[test]
fn keys_are_refused_empty_or_out_of_order() -> TestResult {
    assert_eq!(Keys::<0, 100>::new(Vec::new()), Err(KeysError::Empty));
    let twice = vec![key(1, 0, Ease::Linear)?, key(1, 50, Ease::Linear)?];
    assert_eq!(
        Keys::new(twice),
        Err(KeysError::Unordered { at: at(1, 1)? })
    );
    let back = vec![key(2, 0, Ease::Linear)?, key(1, 50, Ease::Linear)?];
    assert!(Keys::new(back).is_err());
    Ok(())
}

#[test]
fn a_fixed_value_is_written_as_the_bare_integer_and_keys_as_an_object() -> TestResult {
    assert_eq!(
        serde_json::to_string(&Animated::<0, 100>::Fixed(Level::new(40)?))?,
        "40"
    );
    let rise = rise(Ease::Ease)?;
    let text = serde_json::to_string(&rise)?;
    assert!(
        text.starts_with(r#"{"keys":[{"at":"2/1","value":0,"ease":"ease"}"#),
        "{text}"
    );
    assert_eq!(serde_json::from_str::<Animated<0, 100>>(&text)?, rise);
    let bare: Animated<0, 100> = serde_json::from_str(r#"{"keys":[{"at":"0/1","value":7}]}"#)?;
    assert_eq!(bare.keys().first().map(|key| key.ease), Some(Ease::Linear));
    Ok(())
}

#[test]
fn a_split_gives_each_half_its_keys_and_one_at_the_cut() -> TestResult {
    let rise = rise(Ease::Linear)?;
    let (left, right) = rise.split(at(4, 1)?)?;
    let instants =
        |side: &Animated<0, 100>| side.keys().iter().map(|key| key.at).collect::<Vec<_>>();
    assert_eq!(instants(&left), vec![at(2, 1)?, at(4, 1)?]);
    assert_eq!(instants(&right), vec![at(0, 1)?, at(2, 1)?, at(6, 1)?]);
    // Chaque instant de l'image garde sa valeur, de part et d'autre.
    for second in [2, 3, 4] {
        assert_eq!(value(&left, at(second, 1)?)?, value(&rise, at(second, 1)?)?);
    }
    for second in [4, 5, 8, 12] {
        assert_eq!(
            value(&right, at(second - 4, 1)?)?,
            value(&rise, at(second, 1)?)?
        );
    }
    Ok(())
}

#[test]
fn a_split_on_a_key_keeps_its_ease_on_the_right() -> TestResult {
    let rise = rise(Ease::Ease)?;
    let (left, right) = rise.split(at(6, 1)?)?;
    assert_eq!(left.keys().len(), 2);
    assert_eq!(right.keys().first().map(|key| key.ease), Some(Ease::Ease));
    assert_eq!(value(&right, at(2, 1)?)?, value(&rise, at(8, 1)?)?);
    Ok(())
}

#[test]
fn a_fixed_value_splits_into_two_fixed_halves() -> TestResult {
    let fixed = Animated::<0, 100>::Fixed(Level::new(30)?);
    assert_eq!(fixed.split(at(1, 1)?)?, (fixed.clone(), fixed.clone()));
    Ok(())
}

#[test]
fn retimed_keys_move_by_the_clock_and_keep_their_values() -> TestResult {
    let rise = rise(Ease::Linear)?;
    let earlier = rise.retimed(&|instant| instant.checked_sub(at(3, 1)?))?;
    assert_eq!(value(&earlier, at(1, 1)?)?, value(&rise, at(4, 1)?)?);
    assert_eq!(earlier.keys().first().map(|key| key.at), Some(at(-1, 1)?));
    Ok(())
}
