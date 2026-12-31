//! Le roll à la souris (SV-482) : le bord commun de deux clips, et ce qui
//! le sépare d'un rognage. Sur V1, plan1 [0, 3), plan2 [3, 6) et plan3
//! [6, 9) se touchent ; chacun lit [1/2, 7/2) d'un média de 4 s, et ne peut
//! donc s'allonger que d'une demi-seconde, 12 trames, de chaque côté.

use super::*;

use svarog_timeline::Edge;

use crate::domain::Gesture;
use crate::domain::scene::{Block, Lane};

/// La piste et le clip de rang `rank` de V1, tels que la vue les montre.
fn on_v1(scene: &Scene, rank: usize) -> Result<(&Lane, &Block), String> {
    let lane = scene.lanes().first().ok_or("pas de V1")?;
    let block = lane.clips.items().get(rank).ok_or("pas de clip")?;
    Ok((lane, block))
}

/// Les clips, bords et écarts des `trim` d'un lot.
fn trims(op: Option<Op>) -> Vec<(ItemId, Edge, Timecode)> {
    let Some(Op::Batch(ops)) = op else {
        return Vec::new();
    };
    ops.into_iter()
        .filter_map(|op| match op {
            Op::Trim {
                clip, edge, delta, ..
            } => Some((clip, edge, delta)),
            _ => None,
        })
        .collect()
}

/// LE CRITÈRE : la fin de plan2 touche plan3, et son début plan1 : pris
/// en son centre, chacun de ces bords est une coupe à rouler. La fin de
/// plan3, que rien ne touche, reste un rognage, et celle de plan1 après un
/// trou d'une trame aussi, même au centre.
///
/// La mutation qu'il tue, dans `grip/hold.rs` : tout bord pris pour une
/// coupe, ou aucun.
#[test]
fn the_centre_of_a_shared_edge_rolls_and_a_free_edge_trims() -> TestResult {
    let scene = scene(|_| {})?;
    let (lane, plan2) = on_v1(&scene, 1)?;
    assert_eq!(
        Hold::edge(lane, plan2, Edge::Out, true),
        Hold::Roll(track("4"), at(6, 1)?)
    );
    assert_eq!(
        Hold::edge(lane, plan2, Edge::In, true),
        Hold::Roll(track("4"), at(3, 1)?)
    );
    let (lane, plan3) = on_v1(&scene, 2)?;
    assert_eq!(
        Hold::edge(lane, plan3, Edge::Out, true),
        Hold::Edge(clip("8"), Edge::Out)
    );
    let gapped = scene_with_gap()?;
    let (lane, plan1) = on_v1(&gapped, 0)?;
    assert_eq!(
        Hold::edge(lane, plan1, Edge::Out, true),
        Hold::Edge(clip("6"), Edge::Out)
    );
    Ok(())
}

/// Le bord commun de plan2 et plan3, pris du côté de l'un ou de l'autre
/// et non en son centre, rogne ce clip seul.
///
/// La mutation qu'elle tue, dans `grip/hold.rs` : le côté d'un bord commun
/// qui roule encore.
#[test]
fn the_side_of_a_shared_edge_trims_that_clip_alone() -> TestResult {
    let scene = scene(|_| {})?;
    let (lane, plan2) = on_v1(&scene, 1)?;
    assert_eq!(
        Hold::edge(lane, plan2, Edge::Out, false),
        Hold::Edge(plan2.id.clone(), Edge::Out)
    );
    let (lane, plan3) = on_v1(&scene, 2)?;
    assert_eq!(
        Hold::edge(lane, plan3, Edge::In, false),
        Hold::Edge(clip("8"), Edge::In)
    );
    Ok(())
}

/// Plan2 décalé d'une trame : un trou d'une trame entre plan1 et lui.
fn scene_with_gap() -> Result<Scene, Box<dyn std::error::Error>> {
    scene(|reply| {
        reply["clips"][1]["position"] = serde_json::Value::from("73/24");
    })
}

/// LE CRITÈRE : la coupe de 3 s tirée de 12 pixels, 3/10 s, posée sur la
/// trame : un seul lot, plan2 raccourci d'abord de 7/24 s par son début,
/// puis plan1 allongé d'autant par sa fin. L'aperçu les montre tous deux.
///
/// Les mutations qu'elle tue, dans `grip/roll.rs` : l'ordre inversé, que
/// le serveur refuse ; l'écart brut ; un seul clip montré.
#[test]
fn twelve_pixels_on_a_cut_roll_it_by_seven_frames_in_one_batch() -> TestResult {
    let scene = scene(|_| {})?;
    let grip = dragged(&scene, Hold::Roll(track("4"), at(3, 1)?), 12, "4");
    let plan1 = placed("4", "6", Timecode::ZERO, at(79, 24)?)?;
    let plan2 = placed("4", "7", at(79, 24)?, at(6, 1)?)?;
    assert_eq!(shown(&grip), Some(vec![plan1, plan2]));
    let glance = grip.readout().ok_or("pas de bulle")?;
    assert_eq!(
        (glance.gesture, glance.frames, glance.stopped),
        (Gesture::Roll, 7, false)
    );
    let seven = at(7, 24)?;
    let expected = vec![(clip("7"), Edge::In, seven), (clip("6"), Edge::Out, seven)];
    assert_eq!(trims(released(grip)), expected);
    Ok(())
}

/// LE CRITÈRE : la coupe tirée d'une seconde vers la fin s'arrête à la
/// demi-seconde que la source de plan1 laisse, et la bulle dit l'arrêt ;
/// vers le début, à celle que la source de plan2 laisse.
///
/// Les mutations qu'elle tue, dans `grip/room.rs` : la limite jamais lue,
/// qui envoie un roll que le serveur refuse ; la borne prise du mauvais
/// côté de la source.
#[test]
fn a_roll_stops_where_the_media_ends() -> TestResult {
    let scene = scene(|_| {})?;
    let later = dragged(&scene, Hold::Roll(track("4"), at(3, 1)?), 40, "4");
    let glance = later.readout().ok_or("pas de bulle")?;
    assert_eq!((glance.frames, glance.stopped), (12, true));
    let half = at(1, 2)?;
    assert_eq!(
        trims(released(later)).first().map(|trim| trim.2),
        Some(half)
    );
    let earlier = dragged(&scene, Hold::Roll(track("4"), at(3, 1)?), -40, "4");
    let back = at(-1, 2)?;
    assert_eq!(
        trims(released(earlier)).first().map(|trim| trim.2),
        Some(back)
    );
    Ok(())
}

/// V1 verrouillée : l'appui sur la coupe ne prend rien, et rien ne part.
///
/// La mutation qu'elle tue, dans `grip/roll.rs` : la coupe prise sans
/// lire le verrou.
#[test]
fn a_cut_on_a_locked_track_does_not_roll() -> TestResult {
    let scene = scene(|reply| lock(reply, 0))?;
    assert!(!Grip::takes(&scene, Hold::Roll(track("4"), at(3, 1)?)));
    Ok(())
}
