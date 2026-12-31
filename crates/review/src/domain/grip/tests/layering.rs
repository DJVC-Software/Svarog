//! Le glissé d'un calque (`grip/layer.rs`), sur la scène du projet de test
//! à laquelle la page ajoute la piste Titres, la piste 10 : « Titre », le
//! calque 12, en [0, 2), et « Fin », le calque 11, en [8, 10)
//! (`edit/tests/title.rs`).

use super::*;

use svarog_timeline::{Edge, TimeRange};

use crate::domain::edit::tests::title::{off_frame, titled, titre};
use crate::domain::edit::{LayerChange, LayerOp};

/// L'`update` qui pose le calque `id` en `[start, end)`.
fn ranged(id: &str, start: Timecode, end: Timecode) -> Result<Op, Box<dyn std::error::Error>> {
    Ok(Op::Layer(LayerOp::Update {
        layer: clip(id),
        change: LayerChange::Range(TimeRange::new(start, end.checked_sub(start)?)?),
    }))
}

/// « Titre » tiré par son corps de 40 pixels, au-dessus de V1 : une
/// seconde plus loin, sur sa piste, qu'un `update` ne change pas ; gardé
/// sur sa place, et montré là par l'aperçu. « Fin », en 8 s, tiré de 12
/// pixels : 83/10 s, 199,2 trames, posées sur 199/24.
///
/// La mutation qu'elle tue, dans `grip.rs` : un identifiant qu'aucun clip
/// ne porte jamais cherché parmi les calques, et rien ne se prend.
#[test]
fn a_layer_dragged_by_its_body_moves_on_its_own_track() -> TestResult {
    let scene = scene(titled)?;
    let mut grip = dragged(&scene, Hold::Body(clip("12")), 40, "4");
    let moved = placed("10", "12", at(1, 1)?, at(3, 1)?)?;
    assert_eq!(shown(&grip), Some(vec![moved]));
    let edit = Edit {
        op: ranged("12", at(1, 1)?, at(3, 1)?)?,
        guard: vec![titre()?],
    };
    assert_eq!(grip.release(), Some(edit));
    let end = dragged(&scene, Hold::Body(clip("11")), 12, "10");
    let snapped = ranged("11", at(199, 24)?, at(247, 24)?)?;
    assert_eq!(released(end), Some(snapped));
    Ok(())
}

/// La fin de « Titre » tirée de 40 pixels : [0, 3) ; son début, de 40
/// pixels : [1, 2). Son début tiré de 100 pixels, en 5/2 s, passé sa fin :
/// rien n'est proposé, ni aperçu ni écriture, un intervalle vide ne
/// s'écrivant pas.
///
/// La mutation qu'elle tue, dans `grip/layer.rs` : la borne tirée prise
/// pour l'autre, le début rogné posant la fin.
#[test]
fn a_layer_dragged_by_an_edge_moves_that_bound_only() -> TestResult {
    let scene = scene(titled)?;
    let out = dragged(&scene, Hold::Edge(clip("12"), Edge::Out), 40, "10");
    assert_eq!(
        released(out),
        Some(ranged("12", Timecode::ZERO, at(3, 1)?)?)
    );
    let inward = dragged(&scene, Hold::Edge(clip("12"), Edge::In), 40, "10");
    assert_eq!(released(inward), Some(ranged("12", at(1, 1)?, at(2, 1)?)?));
    let past = dragged(&scene, Hold::Edge(clip("12"), Edge::In), 100, "10");
    assert_eq!(past.preview(), None);
    assert_eq!(released(past), None);
    Ok(())
}

/// « Titre » hors trame (`edit/tests/title.rs`), en [3/10, 11/5), tiré de
/// 40 pixels : par son corps, de 13/10 s, 31,2 trames, posées sur 31/24,
/// sa longueur de 45,6 trames sur 46 ; par sa fin, en [7/24, 77/24) ; par
/// son début, en [31/24, 53/24). Chaque borne sur la grille, que le
/// serveur juge toutes deux dès que l'intervalle bouge.
///
/// Les mutations qu'elle tue, dans `grip/layer.rs` : la longueur gardée
/// hors trame au déplacement ; la fin gardée hors trame quand le début est
/// rogné.
#[test]
fn an_off_frame_layer_dragged_lands_both_bounds_on_the_grid() -> TestResult {
    let scene = scene(off_frame)?;
    let body = dragged(&scene, Hold::Body(clip("12")), 40, "10");
    assert_eq!(
        released(body),
        Some(ranged("12", at(31, 24)?, at(77, 24)?)?)
    );
    let out = dragged(&scene, Hold::Edge(clip("12"), Edge::Out), 40, "10");
    assert_eq!(released(out), Some(ranged("12", at(7, 24)?, at(77, 24)?)?));
    let inward = dragged(&scene, Hold::Edge(clip("12"), Edge::In), 40, "10");
    assert_eq!(
        released(inward),
        Some(ranged("12", at(31, 24)?, at(53, 24)?)?)
    );
    Ok(())
}
