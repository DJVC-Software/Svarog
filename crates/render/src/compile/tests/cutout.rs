//! L'incrustation et le masque d'un clip au graphe (SV-447) : l'alpha lu
//! sur une branche à part puis rendu à l'image après ses effets, et le
//! masque, une expression de chaque pixel, posé ensuite.

use svarog_timeline::{Animated, Ease, Key, Keyframe, Keys, Level, Mask, Shape, VideoEffects};

use super::audio::options;
use super::*;

/// `simple_cut` (1920 × 1080) dont le premier clip porte `effects`,
/// compilé.
fn compiled(effects: VideoEffects) -> Result<FilterGraph, Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let [ref mut first, _] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    assert!(timeline.remove_clip(first.id).is_some());
    first.video_effects = effects;
    timeline.add_clip(track, first.clone())?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    Ok(graph)
}

/// Le rang du premier nœud `name` du graphe.
fn rank(graph: &FilterGraph, name: &str) -> Option<usize> {
    graph.nodes.iter().position(|node| node.name == name)
}

/// Tue : l'alpha calculé après les effets — un noir et blanc ôterait le
/// vert avant qu'on le cherche —, rendu avant `vignette`, qui le jette,
/// ou un débordement ôté sur le mauvais écran.
#[test]
fn a_key_reads_the_source_and_joins_the_image_after_its_effects() -> TestResult {
    let graph = compiled(VideoEffects {
        vignette: Animated::Fixed(Level::new(40)?),
        monochrome: Animated::Fixed(Level::new(50)?),
        key: Some(Key::of("#10e020".parse()?)),
        ..VideoEffects::NEUTRAL
    })?;
    assert_eq!(options(&graph, "colorkey", "color"), ["0x10e020"]);
    assert_eq!(options(&graph, "colorkey", "similarity"), ["0.30"]);
    assert_eq!(options(&graph, "colorkey", "blend"), ["0.10"]);
    assert_eq!(options(&graph, "despill", "type"), ["green"]);
    assert_eq!(options(&graph, "despill", "mix"), ["0.50"]);
    let order = ["colorkey", "hue", "vignette", "alphamerge", "overlay"];
    let ranks: Vec<_> = order.iter().map(|name| rank(&graph, name)).collect();
    assert!(ranks.iter().all(Option::is_some), "{ranks:?}");
    assert!(ranks.is_sorted(), "{ranks:?}");
    Ok(())
}

/// Tue : un fond bleu dont le débordement serait ôté comme un vert, ou un
/// fond rouge passé à `despill`, qui ne connaît que le vert et le bleu.
#[test]
fn the_spill_follows_the_screen_and_skips_a_red_one() -> TestResult {
    let blue = compiled(VideoEffects {
        key: Some(Key::of("#0020ff".parse()?)),
        ..VideoEffects::NEUTRAL
    })?;
    assert_eq!(options(&blue, "despill", "type"), ["blue"]);
    let red = compiled(VideoEffects {
        key: Some(Key::of("#ff0000".parse()?)),
        ..VideoEffects::NEUTRAL
    })?;
    assert_eq!(rank(&red, "despill"), None);
    assert!(rank(&red, "colorkey").is_some());
    Ok(())
}

/// Tue : un masque inversé écrit droit, une forme ignorée, ou un centre
/// animé figé à sa première valeur.
#[test]
fn an_inverted_rectangle_with_a_moving_center_reads_its_curve() -> TestResult {
    let key = |at, value| -> Result<Keyframe<0, 100>, Box<dyn StdError>> {
        Ok(Keyframe {
            at: Timecode::new(at, 1)?,
            value: Level::new(value)?,
            ease: Ease::Linear,
        })
    };
    let mask = Mask {
        x: Animated::Keyed {
            keys: Keys::new(vec![key(0, 20)?, key(1, 80)?])?,
        },
        invert: true,
        ..Mask::centered(Shape::Rectangle)
    };
    let graph = compiled(VideoEffects {
        mask: Some(mask),
        ..VideoEffects::NEUTRAL
    })?;
    let alpha = options(&graph, "geq", "a");
    let [alpha] = alpha[..] else {
        return Err(format!("un masque attendu : {alpha:?}").into());
    };
    assert!(
        alpha.starts_with("alpha(X,Y)*(1-clip((1-max(abs("),
        "{alpha}"
    );
    assert!(alpha.contains("if(lt(T,"), "{alpha}");
    assert!(
        rank(&graph, "overlay") > rank(&graph, "geq"),
        "posé sur le fond"
    );
    Ok(())
}
