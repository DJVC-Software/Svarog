//! Les effets de l'image d'un clip au graphe (SV-446) : chacun sur sa
//! seule branche, avant le `pad`, et rien pour un clip sans effet.

use svarog_timeline::{Animated, Ease, Keyframe, Keys, Level, Lut, VideoEffects};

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

/// Les noms des nœuds, dans l'ordre du graphe.
fn names(graph: &FilterGraph) -> Vec<&str> {
    graph.nodes.iter().map(|node| node.name.as_str()).collect()
}

/// Une force fixe.
fn fixed(value: i32) -> Result<Animated<0, 100>, Box<dyn StdError>> {
    Ok(Animated::Fixed(Level::new(value)?))
}

/// Une force qui monte de 0 à `top` entre 0 et 1 s du clip.
fn rising(top: i32) -> Result<Animated<0, 100>, Box<dyn StdError>> {
    let key = |at, value| -> Result<Keyframe<0, 100>, Box<dyn StdError>> {
        Ok(Keyframe {
            at: Timecode::new(at, 1)?,
            value: Level::new(value)?,
            ease: Ease::Linear,
        })
    };
    Ok(Animated::Keyed {
        keys: Keys::new(vec![key(0, 0)?, key(1, top)?])?,
    })
}

/// Tue : un nœud posé pour un clip sans effet.
#[test]
fn a_clip_without_effects_keeps_its_graph() -> TestResult {
    let plain = compiled(VideoEffects::NEUTRAL)?;
    let graph = fixtures::simple_cut()?;
    let files = Files::of(&graph)?;
    let before = compile(&graph, files.assets(), None, None)?;
    assert_eq!(plain.to_string(), before.to_string());
    Ok(())
}

/// Tue : une force écrite telle quelle plutôt que traduite, un effet
/// oublié, l'ordre de l'étalonnage perdu, ou les effets posés après le
/// `pad`, sur les bandes noires.
#[test]
fn fixed_effects_write_their_filters_in_grading_order_before_the_pad() -> TestResult {
    let graph = compiled(VideoEffects {
        blur: fixed(30)?,
        sharpen: fixed(50)?,
        vignette: fixed(40)?,
        grain: fixed(20)?,
        monochrome: fixed(60)?,
        lut: Some(Lut::full("/looks/chaud.cube".to_owned())),
        ..VideoEffects::NEUTRAL
    })?;
    assert_eq!(options(&graph, "lut3d", "file"), ["/looks/chaud.cube"]);
    assert_eq!(options(&graph, "hue", "s"), ["0.40"]);
    // 30 × 1080 / 5400 pixels : 6.
    assert_eq!(options(&graph, "gblur", "sigma"), ["6.00"]);
    assert_eq!(options(&graph, "unsharp", "la"), ["0.75"]);
    assert_eq!(options(&graph, "vignette", "angle"), ["(40)*PI/200"]);
    assert_eq!(options(&graph, "noise", "c0s"), ["6"]);
    let names = names(&graph);
    let rank = |name| names.iter().position(|n| *n == name);
    let order = [
        "lut3d", "hue", "gblur", "unsharp", "vignette", "noise", "pad",
    ];
    let ranks: Vec<_> = order.iter().map(|name| rank(*name)).collect();
    assert!(ranks.iter().all(Option::is_some), "{names:?}");
    assert!(ranks.is_sorted(), "{names:?}");
    Ok(())
}

/// Tue : un flou animé rendu à une force fixe, ou mêlé sans courbe.
#[test]
fn an_animated_blur_is_rendered_at_its_peak_and_mixed_by_its_curve() -> TestResult {
    let graph = compiled(VideoEffects {
        blur: rising(50)?,
        ..VideoEffects::NEUTRAL
    })?;
    assert_eq!(options(&graph, "gblur", "sigma"), ["10.00"]);
    let mixed = options(&graph, "blend", "all_expr");
    let [expression] = mixed[..] else {
        return Err(format!("un mélange attendu : {mixed:?}").into());
    };
    assert!(expression.starts_with("A+(B-A)*(if(lt(T,"), "{expression}");
    assert!(expression.ends_with(")/50"), "{expression}");
    Ok(())
}

/// Tue : une LUT à moitié posée entière, ou mêlée par une autre échelle
/// que ses centièmes.
#[test]
fn a_lut_at_half_strength_is_mixed_with_the_image() -> TestResult {
    let graph = compiled(VideoEffects {
        lut: Some(Lut {
            path: "look.cube".to_owned(),
            strength: fixed(50)?,
        }),
        ..VideoEffects::NEUTRAL
    })?;
    assert_eq!(options(&graph, "blend", "all_expr"), ["A+(B-A)*(50)/100"]);
    assert_eq!(options(&graph, "lut3d", "file"), ["look.cube"]);
    Ok(())
}

/// Tue : un noir et blanc animé écrit à sa première valeur seulement.
#[test]
fn an_animated_monochrome_reads_its_curve_every_frame() -> TestResult {
    let graph = compiled(VideoEffects {
        monochrome: rising(100)?,
        ..VideoEffects::NEUTRAL
    })?;
    let saturation = options(&graph, "hue", "s");
    assert!(
        saturation.iter().all(|s| s.starts_with("1-(if(lt(t,")),
        "{saturation:?}"
    );
    assert_eq!(saturation.len(), 1);
    Ok(())
}
