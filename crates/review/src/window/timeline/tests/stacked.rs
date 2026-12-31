//! Les pistes vidéo s'empilent comme l'image (SV-442) : V2, ajoutée après
//! V1 dans le fichier, passe devant elle et se montre au-dessus ; le
//! pointeur vise, à la frontière de deux rangées, la piste que la rangée
//! dessinée nomme.

use egui::{Pos2, pos2};
use egui_kittest::Harness;

use super::lanes::tracks;
use super::{Drawn, NO_MEDIA, Sight, TestResult, drawn, node, origin, scene};
use crate::domain::Op;
use crate::window::timeline::ROW;

/// Le haut de la rangée de la piste nommée `name` : son nom en tient la
/// moitié du haut (`lanes.rs`).
fn top(harness: &Harness<'_, Drawn>, name: &str) -> Result<f32, String> {
    Ok(node(harness, name)?.rect().top())
}

/// Le clip de V1, pris en son milieu et glissé de 12 pixels vers la
/// droite jusqu'à la hauteur `y` ; la piste du `move` rendu.
fn dropped_at(y: f32) -> Result<String, Box<dyn std::error::Error>> {
    let mut harness = drawn(scene(&tracks(&["V1", "V2"]), NO_MEDIA)?, Sight::default());
    let from = pos2(origin(&harness)? + 12.0, top(&harness, "V1")? + ROW / 2.0);
    harness.drag_at(from);
    harness.step();
    for to in [from + egui::vec2(6.0, 0.0), Pos2::new(from.x + 12.0, y)] {
        harness.hover_at(to);
        harness.step();
    }
    harness.drop_at(Pos2::new(from.x + 12.0, y));
    harness.run_steps(2);
    match harness.state().edits.last().map(|edit| &edit.op) {
        Some(Op::Move { track, .. }) => Ok(track.0.clone()),
        other => Err(format!("aucun déplacement : {other:?}").into()),
    }
}

/// V1 (piste 0) puis V2 (piste 1) dans le fichier : V2 se dessine
/// une rangée au-dessus de V1.
///
/// La mutation qu'elle tue, dans `window/lanes.rs` : les rangées dans
/// l'ordre du serveur, V1 en haut sous V2 qui la couvre.
#[test]
fn the_later_video_track_is_drawn_above_the_earlier() -> TestResult {
    let harness = drawn(scene(&tracks(&["V1", "V2"]), NO_MEDIA)?, Sight::default());
    let (above, below) = (top(&harness, "V2")?, top(&harness, "V1")?);
    assert!(
        (below - above - ROW).abs() < 0.5,
        "V2 en {above}, V1 en {below}"
    );
    Ok(())
}

/// LE CRITÈRE : le clip de V1 lâché un demi-point au-dessus de la
/// frontière des deux rangées va sur V2, celle qu'on y voit ; un
/// demi-point au-dessous, il reste sur V1.
///
/// La mutation qu'elle tue, dans `window/lanes.rs` : `under` qui compte
/// les rangées dans l'ordre du serveur quand le dessin suit l'image, et
/// vise V1 sous la rangée dessinée de V2.
#[test]
fn at_the_edge_of_two_rows_the_pointer_aims_at_the_row_drawn() -> TestResult {
    let harness = drawn(scene(&tracks(&["V1", "V2"]), NO_MEDIA)?, Sight::default());
    let edge = top(&harness, "V1")?;
    drop(harness);
    assert_eq!(dropped_at(edge - 0.5)?, "1");
    assert_eq!(dropped_at(edge + 0.5)?, "0");
    Ok(())
}
