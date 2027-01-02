//! Le panoramique d'une piste ou d'un clip (SV-413), réglé comme le volume
//! (`fader.rs`) : glissé, à la molette dans la colonne des pistes, le
//! double-clic au centre. Il se lit
//! « C » au centre, « G 40 » à gauche, « D 40 » à droite, comme sur une
//! console française.

use egui::{Id, Rect, Ui};

use super::fader::{Face, Fader, Grip};

/// Le libellé du réglage.
pub(in crate::window) const PAN: &str = "Panoramique";
/// La largeur du réglage, en points.
pub(in crate::window) const WIDTH: f32 = 44.0;
/// Combien un point de glissé déplace, et un cran de molette.
const STEPS: (f32, f32) = (1.0, 5.0);

/// Le réglage du panoramique `value` dans `place`, sous l'identifiant
/// `id`, qui prend du pointeur ce que dit `grip` ; le panoramique que le geste fini demande.
pub(in crate::window) fn knob(
    ui: &Ui,
    (place, id): (Rect, Id),
    value: i32,
    grip: Grip,
) -> Option<i32> {
    let fader = Fader {
        id,
        label: PAN,
        range: (-100, 100),
        neutral: 0,
        steps: STEPS,
        grip,
    };
    fader.show(ui, place, (value, &face))
}

/// Ce que le réglage montre d'un panoramique `value`.
fn face(value: i32) -> Face {
    #[expect(clippy::cast_precision_loss, reason = "de -100 à 100")]
    let at = (value + 100) as f32 / 200.0;
    Face {
        text: shown(value),
        at,
        from: 0.5,
    }
}

/// `value` lu comme une console française : « C », « G 40 », « D 40 ».
pub(in crate::window) fn shown(value: i32) -> String {
    match value {
        0 => "C".to_owned(),
        left if left < 0 => format!("G {}", left.unsigned_abs()),
        right => format!("D {right}"),
    }
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn a_pan_reads_center_left_or_right() {
        assert_eq!(shown(0), "C");
        assert_eq!(shown(-40), "G 40");
        assert_eq!(shown(100), "D 100");
    }
}
