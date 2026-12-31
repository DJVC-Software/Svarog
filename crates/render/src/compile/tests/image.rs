//! L'image transformée d'un clip au graphe (SV-396) : la pose sur sa
//! seule branche, et rien de changé pour un clip neutre.

use svarog_timeline::{Level, Transform};

use super::audio::options;
use super::*;

/// `simple_cut` dont le premier clip porte `transform`, compilé.
fn compiled(transform: Transform) -> Result<FilterGraph, Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let [ref mut first, _] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    assert!(timeline.remove_clip(first.id).is_some());
    first.transform = transform;
    timeline.add_clip(track, first.clone())?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    Ok(graph)
}

/// Tue : une pose écrite pour un clip neutre, qui changerait le graphe de
/// tous les montages d'avant.
#[test]
fn a_neutral_clip_adds_no_node_and_keeps_its_pad() -> TestResult {
    let graph = compiled(Transform::IDENTITY)?;
    assert_eq!(options(&graph, "pad", "x").len(), 2, "un `pad` par clip");
    assert!(options(&graph, "overlay", "x").is_empty());
    Ok(())
}

/// Le premier clip seul est posé ; le second garde son `pad`.
///
/// Tue : une pose sur la branche voisine, un signe de décalage perdu,
/// l'opacité écrite en entier, ou les bords recadrés oubliés.
#[test]
fn a_transformed_clip_is_laid_on_the_frame_by_its_own_branch() -> TestResult {
    let graph = compiled(Transform {
        x: svarog_timeline::Animated::Fixed(Level::new(-40)?),
        y: svarog_timeline::Animated::Fixed(Level::new(25)?),
        scale: svarog_timeline::Animated::Fixed(Level::new(150)?),
        rotation: svarog_timeline::Animated::Fixed(Level::new(-30)?),
        opacity: svarog_timeline::Animated::Fixed(Level::new(5)?),
        crop_right: svarog_timeline::Animated::Fixed(Level::new(10)?),
        ..Transform::IDENTITY
    })?;
    assert_eq!(options(&graph, "pad", "x").len(), 1);
    assert_eq!(options(&graph, "overlay", "x"), ["(W-w)/2-40"]);
    assert_eq!(options(&graph, "overlay", "y"), ["(H-h)/2+25"]);
    assert_eq!(options(&graph, "scale", "w")[1], "iw*150/100");
    assert_eq!(options(&graph, "rotate", "a"), ["-30*PI/180"]);
    assert_eq!(options(&graph, "colorchannelmixer", "aa"), ["0.05"]);
    assert_eq!(options(&graph, "drawbox", "x"), ["iw*90/100"]);
    assert_eq!(options(&graph, "drawbox", "w"), ["iw*10/100"]);
    Ok(())
}

/// De `values[0]` à 0 s à `values[1]` à 1 s.
fn keys<const MIN: i32, const MAX: i32>(
    values: [i32; 2],
) -> Result<svarog_timeline::Keys<MIN, MAX>, Box<dyn StdError>> {
    let mut keys = Vec::new();
    for (at, value) in [0, 1].into_iter().zip(values) {
        keys.push(svarog_timeline::Keyframe {
            at: svarog_timeline::Timecode::new(at, 1)?,
            value: Level::new(value)?,
            ease: svarog_timeline::Ease::Linear,
        });
    }
    Ok(svarog_timeline::Keys::new(keys)?)
}

/// Des images clés (SV-422) : chaque filtre de la pose relit son réglage
/// à chaque trame, et un membre resté neutre n'ajoute rien.
///
/// Tue : une valeur figée à sa première image clé, l'opacité laissée à
/// `colorchannelmixer` qui ne relit pas le temps, ou une rotation neutre
/// écrite quand même.
#[test]
fn an_animated_clip_reads_its_keys_at_each_frame() -> TestResult {
    let graph = compiled(Transform {
        x: svarog_timeline::Animated::Keyed {
            keys: keys([0, 80])?,
        },
        opacity: svarog_timeline::Animated::Keyed {
            keys: keys([0, 100])?,
        },
        ..Transform::IDENTITY
    })?;
    assert_eq!(
        options(&graph, "overlay", "x"),
        ["(W-w)/2+(if(lt(t,0/1),0,if(lt(t,1/1),0+(80)*((t-0/1)/(1/1-0/1)),80)))"]
    );
    assert_eq!(options(&graph, "overlay", "y"), ["(H-h)/2+(0)"]);
    let alpha = options(&graph, "geq", "a");
    assert_eq!(alpha.len(), 1);
    assert!(
        alpha[0].starts_with("alpha(X,Y)*(if(lt(T,0/1),0,"),
        "{alpha:?}"
    );
    assert!(options(&graph, "colorchannelmixer", "aa").is_empty());
    assert!(options(&graph, "rotate", "a").is_empty());
    assert!(options(&graph, "drawbox", "x").is_empty());
    Ok(())
}
