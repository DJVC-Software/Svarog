//! Le volume d'une piste (SV-378) ou d'un clip (SV-391), réglé comme sur
//! une console (SV-413) : glissé, à la molette dans la colonne des pistes
//! (pas dans l'inspecteur, SV-544), le double-clic à 100 %, et
//! lu en pour cent **et** en décibels, « 70 % · −3,1 dB ».
//!
//! Le geste est celui de tout réglage glissé (`fader.rs`) : un seul
//! `set_track` ou `set_clip` par geste. Le curseur de la règle est à la
//! racine du volume rapporté au plus fort : 100 % tombe au milieu, comme
//! le 0 dB d'un fader, et les volumes bas gardent de la course.

use egui::{Id, Rect, Ui};

use super::fader::{Face, Fader, Grip};

/// Le libellé du réglage d'une piste, que le survol montre aussi.
const VOLUME: &str = "Volume";
/// La largeur du réglage, en points : de quoi lire « 400 % · +12,0 dB ».
pub(in crate::window) const WIDTH: f32 = 100.0;
/// Le plus fort volume que le moteur prend (`Volume::MAX`).
const MAX: u16 = 400;
/// Combien de pour cent un point de glissé ajoute, et un cran de molette.
const STEPS: (f32, f32) = (2.0, 5.0);

/// Le réglage du volume `value` de la piste d'identifiant `track` dans
/// `place`, qui prend du pointeur ce que dit `grip` ; le volume que le geste fini demande.
pub(super) fn show(ui: &Ui, place: Rect, (track, value): (&str, u16), grip: Grip) -> Option<u16> {
    let id = ui.id().with((VOLUME, track));
    knob(ui, (place, id, VOLUME), value, grip)
}

/// Le réglage d'un volume `value` dans `place`, sous l'identifiant `id`
/// et le libellé `label`, qui prend du pointeur ce que dit `grip` ; le volume que le geste fini
/// demande. Celui d'une piste, et celui d'un clip dans l'inspecteur.
pub(in crate::window) fn knob(
    ui: &Ui,
    (place, id, label): (Rect, Id, &str),
    value: u16,
    grip: Grip,
) -> Option<u16> {
    let fader = Fader {
        id,
        label,
        range: (0, i32::from(MAX)),
        neutral: 100,
        steps: STEPS,
        grip,
    };
    let asked = fader.show(ui, place, (i32::from(value), &face))?;
    u16::try_from(asked).ok()
}

/// Ce que le réglage montre d'un volume `percent`.
fn face(percent: i32) -> Face {
    let ratio = f64::from(percent) / f64::from(MAX);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "une place à l'écran, de 0 à 1"
    )]
    let at = ratio.max(0.0).sqrt() as f32;
    Face {
        text: shown(percent),
        at,
        from: 0.0,
    }
}

/// `percent` en pour cent et en décibels, à la française : « 70 % · −3,1
/// dB », « 0 % · −∞ dB ».
pub(in crate::window) fn shown(percent: i32) -> String {
    format!("{percent} % · {}", decibels(percent))
}

/// Le gain de `percent` en décibels, au dixième, virgule décimale et vrai
/// signe moins.
fn decibels(percent: i32) -> String {
    if percent <= 0 {
        return "−∞ dB".to_owned();
    }
    let gain = 20.0 * (f64::from(percent) / 100.0).log10();
    let tenth = (gain * 10.0).round() / 10.0;
    let sign = if tenth < 0.0 {
        "−"
    } else if tenth > 0.0 {
        "+"
    } else {
        ""
    };
    format!("{sign}{:.1} dB", tenth.abs()).replace('.', ",")
}

/// `percent` tel que le champ du volume d'un clip le montre, en décibels
/// au dixième : « −3,1 », « 0 », « −∞ » (SV-482).
pub(in crate::window) fn typed_decibels(percent: u16) -> String {
    let shown = decibels(i32::from(percent));
    let number = shown.trim_end_matches(" dB").trim_start_matches('+');
    number.strip_suffix(",0").unwrap_or(number).to_owned()
}

/// Le volume, en pour cent, que `typed` écrit en décibels : « −3 »,
/// « -6,5 dB », « +2.5 », « −∞ » ; ramené dans `[0, 400]`, `None` s'il ne
/// s'écrit pas en nombre.
pub(in crate::window) fn read_decibels(typed: &str) -> Option<u16> {
    let typed = typed.trim().trim_end_matches("dB").trim();
    let plain = typed.replace('−', "-").replace(',', ".");
    if matches!(plain.as_str(), "-∞" | "-inf" | "∞") {
        return Some(0);
    }
    let gain: f64 = plain.trim_start_matches('+').parse().ok()?;
    if !gain.is_finite() {
        return None;
    }
    let percent = (100.0 * 10_f64.powf(gain / 20.0))
        .round()
        .clamp(0.0, f64::from(MAX));
    // Borné à `[0, 400]` et arrondi : la conversion ne perd rien.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "borné"
    )]
    let percent = percent as u16;
    Some(percent)
}

#[cfg(test)]
mod tests {
    use super::{read_decibels, shown, typed_decibels};

    #[test]
    fn a_clip_volume_reads_back_from_its_decibels() {
        assert_eq!(typed_decibels(70), "−3,1");
        assert_eq!(typed_decibels(100), "0");
        assert_eq!(typed_decibels(0), "−∞");
        assert_eq!(read_decibels("−3,1"), Some(70));
        assert_eq!(read_decibels("-6 dB"), Some(50));
        assert_eq!(read_decibels("+12"), Some(398));
        assert_eq!(read_decibels("+40"), Some(400));
        assert_eq!(read_decibels("−∞"), Some(0));
        assert_eq!(read_decibels("fort"), None);
    }

    #[test]
    fn a_volume_reads_in_percent_and_in_decibels() {
        assert_eq!(shown(100), "100 % · 0,0 dB");
        assert_eq!(shown(70), "70 % · −3,1 dB");
        assert_eq!(shown(50), "50 % · −6,0 dB");
        assert_eq!(shown(400), "400 % · +12,0 dB");
        assert_eq!(shown(0), "0 % · −∞ dB");
    }
}
