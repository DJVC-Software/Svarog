//! Le port d'un média de la liste sur une piste (`carry.rs`), sur la scène
//! du projet de test : à 24 i/s et 40 pixels par seconde, la tête de
//! lecture en zéro ; au catalogue, plan2, le média 1, dure 4 s. Un pixel y
//! vaut 1/40 s, une trame 1/24 s : chaque instant tiré est écrit à la main
//! depuis ses pixels, chaque attendu en trames.

use serde_json::Value;
use svarog_timeline::TimeRange;

use super::*;
use crate::domain::edit::tests::title::titles_track;
use crate::domain::{MediaPage, Page};

/// Le média `medium` porté au-dessus de la piste `over`, `x` pixels après
/// le bord gauche de la vue.
fn carried(scene: &Scene, medium: &str, over: &str, x: i32) -> Carry {
    let mut carry = Carry::new(medium);
    let track = track(over);
    let spot = Spot { track: &track, x };
    carry.over(scene, &stage(Timecode::ZERO), Some(spot));
    carry
}

/// L'insertion du média `media` sur la piste `on` en `at`, lu de zéro sur
/// `length`, sans garde.
fn insert(on: &str, at: Timecode, media: &str, length: Timecode) -> TestOutcome<Edit> {
    let op = Op::Insert {
        track: track(on),
        at,
        media: media.to_owned(),
        source: TimeRange::new(Timecode::ZERO, length)?,
    };
    Ok(Edit {
        op,
        guard: Vec::new(),
    })
}

type TestOutcome<T> = Result<T, Box<dyn std::error::Error>>;

/// La scène du projet de test, plan2 durant `duration` au catalogue.
fn plan2_lasting(duration: &str) -> TestOutcome<Scene> {
    let page: Page = serde_json::from_str(include_str!("../../scene/tests/test-100.json"))?;
    let mut media: Value = serde_json::from_str(include_str!("../../scene/tests/test-media.json"))?;
    media["media"][1]["duration"] = Value::from(duration);
    let media: MediaPage = serde_json::from_value(media)?;
    Ok(Scene::assemble(vec![page], vec![media])?)
}

/// Plan2 déposé sur V1 à 160 pixels, 4 s, s'insère là, lu de zéro sur ses
/// 4 s, et l'aperçu le montre de 4 s à 8 s sous son nom ; à 163 pixels,
/// 163/40 s, 97,8 trames, il part en 49/12 s, la trame 98.
///
/// Les mutations qu'il tue, dans `grip/carry.rs` : l'instant brut proposé,
/// hors trame ; l'aperçu nommé par l'identifiant du média.
#[test]
fn plan2_dropped_on_v1_is_inserted_whole_at_the_frame_under_the_pointer() -> TestResult {
    let scene = scene(|_| {})?;
    let carry = carried(&scene, "1", "4", 160);
    let laid = Preview::Medium {
        track: track("4"),
        span: TimeRange::new(at(4, 1)?, at(4, 1)?)?,
        label: "plan2.mp4".to_owned(),
    };
    assert_eq!(carry.preview(), Some(&laid));
    let at_four = insert("4", at(4, 1)?, "1", at(4, 1)?)?;
    assert_eq!(carry.release(), Some(at_four));
    let off = carried(&scene, "1", "4", 163).release();
    assert_eq!(off, Some(insert("4", at(49, 12)?, "1", at(4, 1)?)?));
    Ok(())
}

/// À 124 pixels, 3,1 s, le dépôt est à quatre pixels de la coupe de plan1
/// et plan2 : il la prend, en 3 s. La tête de lecture en 5 s aimante de
/// même un dépôt à 203 pixels.
///
/// La mutation qu'il tue, dans `grip/carry.rs` : l'aimant sans cible, qui
/// pose le dépôt de 124 pixels en 37/12 s et coupe plan2 à deux trames de
/// son début.
#[test]
fn a_drop_within_six_pixels_of_a_cut_or_of_the_playhead_lands_on_it() -> TestResult {
    let scene = scene(|_| {})?;
    let near_cut = carried(&scene, "1", "4", 124).release();
    assert_eq!(near_cut, Some(insert("4", at(3, 1)?, "1", at(4, 1)?)?));
    let mut carry = Carry::new("1");
    let v1 = track("4");
    let spot = Spot { track: &v1, x: 203 };
    carry.over(&scene, &stage(at(5, 1)?), Some(spot));
    let on_playhead = insert("4", at(5, 1)?, "1", at(4, 1)?)?;
    assert_eq!(carry.release(), Some(on_playhead));
    Ok(())
}

/// Plan2 durant 4,19 s, 100,56 trames : il se lit sur ses 100 premières
/// trames, 25/6 s ; la trame 101 déborderait du média. Durant 1/30 s,
/// moins d'une trame, il ne propose rien.
///
/// Les mutations qu'elle tue, dans `grip/carry.rs` : la durée du média
/// envoyée telle quelle, que le serveur refuserait hors trame ; la trame
/// la plus proche au lieu de la dernière entière, qui déborde.
#[test]
fn a_medium_between_two_frames_is_read_to_its_last_whole_frame() -> TestResult {
    let scene = plan2_lasting("419/100")?;
    let whole = carried(&scene, "1", "4", 160).release();
    assert_eq!(whole, Some(insert("4", at(4, 1)?, "1", at(25, 6)?)?));
    let short = plan2_lasting("1/30")?;
    assert_eq!(carried(&short, "1", "4", 160).release(), None);
    Ok(())
}

/// V1 verrouillée : rien n'est proposé. Le pointeur parti des pistes, ce
/// qui était proposé tombe. Un média que la scène ne porte pas ne propose
/// rien.
///
/// La mutation qu'elle tue, dans `grip/carry.rs` : le verrou jamais lu, et
/// l'insertion qui part se faire refuser en `track_locked`.
#[test]
fn nothing_is_proposed_on_a_locked_lane_off_the_lanes_or_for_an_unknown_medium() -> TestResult {
    let locked = scene(|reply| lock(reply, 0))?;
    let on_locked = carried(&locked, "1", "4", 160);
    assert_eq!(on_locked.preview(), None);
    assert_eq!(on_locked.release(), None);
    let scene = scene(|_| {})?;
    let mut left = carried(&scene, "1", "4", 160);
    left.over(&scene, &stage(Timecode::ZERO), None);
    assert_eq!(left.preview(), None);
    assert_eq!(left.release(), None);
    assert_eq!(carried(&scene, "99", "4", 160).release(), None);
    Ok(())
}

/// Titres, une piste de titres, la piste 10, sous les deux autres : plan2
/// porté au-dessus d'elle à 160 pixels ne s'y dessine pas, et son dépôt
/// n'envoie rien.
///
/// La mutation qu'elle tue, dans `grip/carry.rs` : la nature de la piste
/// jamais lue, et plan2 inséré sur Titres, ce que le serveur écrit.
#[test]
fn nothing_is_proposed_on_a_title_track() -> TestResult {
    let titled = scene(|reply| titles_track(reply, "10", "Titres"))?;
    let carry = carried(&titled, "1", "10", 160);
    assert_eq!(carry.preview(), None);
    assert_eq!(carry.release(), None);
    Ok(())
}
