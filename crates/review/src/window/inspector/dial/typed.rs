//! Le champ d'un membre qui se tape aussi (SV-482) : l'opacité, à côté de
//! son réglage. Tant qu'il n'a pas le clavier, il montre la valeur de la
//! scène ; Entrée demande ce qu'on y a tapé, un entier, ou un décimal
//! arrondi, le signe `%` toléré. Une valeur hors des bornes s'arrête à la
//! borne, comme un glissé (`Panel::write`).

use egui::{Id, TextEdit, Ui, WidgetInfo, vec2};

use super::super::sheet::ENTER;

/// La largeur du champ, en points, tenue même dans une colonne plus
/// étroite : celle des réglages n'a plus de plancher (SV-492).
const WIDTH: f32 = 36.0;

/// Le champ du membre `label` du réglage `id`, de valeur `value`, actif si
/// `open` ; la valeur qu'Entrée demande.
pub(super) fn field(ui: &mut Ui, (id, label): (Id, &str), value: i32, open: bool) -> Option<i32> {
    let id = id.with("champ");
    let typing = ui.memory(|memory| memory.has_focus(id));
    let mut text = typing
        .then(|| ui.data(|data| data.get_temp::<String>(id)))
        .flatten()
        .unwrap_or_else(|| value.to_string());
    let edit = TextEdit::singleline(&mut text)
        .id(id)
        .return_key(open.then_some(ENTER))
        .desired_width(WIDTH)
        .min_size(vec2(WIDTH, 0.0));
    let response = ui.add_enabled(open || typing, edit);
    let named = format!("{label} · saisie");
    response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(open, "", &text, "");
        info.label = Some(named.clone());
        info
    });
    ui.data_mut(|data| data.insert_temp(id, text.clone()));
    let entered = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    entered.then(|| read(&text)).flatten()
}

/// L'entier que `typed` écrit : « 80 », « 80 % », « 72,6 » arrondi.
fn read(typed: &str) -> Option<i32> {
    let plain = typed.trim().trim_end_matches('%').trim().replace(',', ".");
    let value: f64 = plain.replace('−', "-").parse().ok()?;
    // Borné bien au-delà des membres, puis arrondi : rien ne se tronque.
    #[expect(clippy::cast_possible_truncation, reason = "borné et arrondi")]
    let whole = value.clamp(-50_000.0, 50_000.0).round() as i32;
    value.is_finite().then_some(whole)
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn a_typed_member_reads_a_whole_or_a_rounded_decimal() {
        assert_eq!(read("80"), Some(80));
        assert_eq!(read(" 80 % "), Some(80));
        assert_eq!(read("72,6"), Some(73));
        assert_eq!(read("−5"), Some(-5));
        assert_eq!(read("opaque"), None);
    }
}
