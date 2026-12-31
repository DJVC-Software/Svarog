//! Une section de réglages glissés de l'inspecteur d'un clip : la
//! transformation (SV-396, `transform.rs`) et la couleur (SV-397,
//! `color.rs`) de son image, comme les panneaux de Premiere, Resolve ou
//! `CapCut`.
//!
//! **Chaque réglage se glisse, rien ne part pendant le glissé** : le
//! nombre suit le pointeur dans la mémoire d'egui, et le relâchement
//! demande la valeur entière de la section avec ce membre changé, qui
//! part en un seul `set_clip` (`domain/edit/look.rs`). Le double-clic
//! rend le membre neutre, « Réinitialiser » la section entière, chacun en
//! un pas. Le même geste que le volume d'une piste (`rack/volume.rs`),
//! avec les bornes, le pas et l'unité de chaque membre.
//!
//! **Un membre peut se taper aussi** (SV-482, `dial/typed.rs`) : l'opacité
//! porte un champ à côté de son réglage, validé d'Entrée, en un seul
//! `set_clip` comme le glissé.
//!
//! **Sur une piste verrouillée, tout se montre sans se changer.**

mod typed;

use egui::{Align2, Id, Rect, Response, Sense, Ui, WidgetInfo, vec2};
use svarog_timeline::Level;

use super::super::style::MUTED;
use super::column;
use super::fold::fold;
use super::keying::{self, Gesture, Mark};
use crate::domain::ItemId;
use crate::look::ACCENT;

/// Le libellé du bouton qui rend la section neutre.
const RESET: &str = "Réinitialiser";
/// La taille d'un réglage, en points.
const SIZE: [f32; 2] = [72.0, 18.0];
/// Ce que le survol explique.
const HINT: &str = "Glisser pour régler, double-clic pour la valeur neutre";

/// Un membre d'une section, tel que l'inspecteur le règle.
pub(super) struct Member {
    label: &'static str,
    unit: &'static str,
    /// Combien d'unités un point de glissé ajoute.
    per_point: f32,
    /// Vrai si un champ à côté du réglage le tape aussi.
    typed: bool,
}

/// Le membre `label`, en `unit`, de `per_point` unités par point glissé.
pub(super) const fn member(label: &'static str, unit: &'static str, per_point: f32) -> Member {
    Member {
        label,
        unit,
        per_point,
        typed: false,
    }
}

/// Le membre `label` comme [`member`], qu'un champ tape aussi (SV-482).
pub(super) const fn typed(label: &'static str, unit: &'static str, per_point: f32) -> Member {
    Member {
        typed: true,
        ..member(label, unit, per_point)
    }
}

/// Ce qu'une section règle d'une valeur `T` : son titre, ses membres
/// dans l'ordre où elle les montre, la valeur neutre, et comment lire et
/// écrire le membre d'un rang.
pub(super) struct Panel<T: 'static> {
    pub(super) title: &'static str,
    pub(super) members: &'static [Member],
    pub(super) neutral: T,
    pub(super) read: fn(T, usize) -> i32,
    /// La valeur dont le membre d'un rang est changé, ramené dans ses
    /// bornes : un glissé qui les passe s'arrête à la borne.
    pub(super) write: fn(T, usize, i32) -> T,
    /// Une ligne de plus sous les réglages glissés, pour ce qui ne se
    /// glisse pas — la voix claire des effets du son (SV-414) ; la valeur
    /// qu'elle demande.
    pub(super) more: Option<More<T>>,
}

/// Une ligne de plus d'une section : elle se dessine, et rend la valeur
/// qu'un geste y demande.
pub(super) type More<T> = fn(&mut Ui, &Held<'_, T>) -> Option<T>;

/// Ce que la section montre : le clip, sa valeur, si une écriture peut
/// partir sur une piste qui n'est pas verrouillée, et la marque de chaque
/// membre dans la colonne des images clés — aucune colonne si `marks` est
/// vide (SV-422).
pub(super) struct Held<'a, T> {
    pub(super) clip: &'a ItemId,
    pub(super) value: T,
    pub(super) open: bool,
    pub(super) marks: &'a [Mark],
}

/// Ce qu'un geste fini de la section demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked<T> {
    /// La valeur entière, un membre changé ou toute la section rendue
    /// neutre.
    Value(T),
    /// Un clic de la colonne des images clés, sur le membre de ce rang.
    Key(usize, Gesture),
}

/// La section `panel` de `held`, une carte repliable (SV-410) ; ce qu'un
/// réglage relâché, un double-clic, « Réinitialiser » ou un clic de la
/// colonne des images clés demande.
pub(super) fn section<T: Copy + PartialEq>(
    ui: &mut Ui,
    panel: &Panel<T>,
    held: &Held<'_, T>,
) -> Option<Asked<T>> {
    fold(ui, panel.title, |ui| body(ui, panel, held))
}

/// Le corps de la section, dans sa carte : les réglages, puis
/// « Réinitialiser » ; ce qu'un geste fini demande. La carte
/// Transformation y ajoute le suivi du sujet (SV-502).
pub(super) fn body<T: Copy + PartialEq>(
    ui: &mut Ui,
    panel: &Panel<T>,
    held: &Held<'_, T>,
) -> Option<Asked<T>> {
    let columns = if held.marks.is_empty() { 2 } else { 3 };
    let asked = column::grid(ui, panel.title, columns, |ui| {
        let dialed = dials(ui, panel, held);
        let more = panel.more.and_then(|row| row(ui, held)).map(Asked::Value);
        dialed.or(more)
    });
    let neutral = held.value == panel.neutral;
    let reset = ui
        .add_enabled(held.open && !neutral, egui::Button::new(RESET))
        .clicked();
    if reset {
        Some(Asked::Value(panel.neutral))
    } else {
        asked
    }
}

/// Une ligne par membre ; ce que le premier geste fini demande.
pub(super) fn dials<T: Copy>(
    ui: &mut Ui,
    panel: &Panel<T>,
    held: &Held<'_, T>,
) -> Option<Asked<T>> {
    let mut asked = None;
    for (rank, member) in panel.members.iter().enumerate() {
        column::label(ui, member.label);
        let id = Id::new((panel.title, held.clip, member.label));
        let value = (panel.read)(held.value, rank);
        let dial = |ui: &mut Ui| {
            let (place, _) = ui.allocate_exact_size(vec2(SIZE[0], SIZE[1]), Sense::hover());
            let dial = Dial {
                member,
                id,
                neutral: (panel.read)(panel.neutral, rank),
                place,
                enabled: held.open,
            };
            dial.show(ui, value)
        };
        let dialed = if member.typed {
            ui.horizontal(|ui| {
                let dialed = dial(ui);
                let typed = typed::field(ui, (id, member.label), value, held.open);
                dialed.or(typed)
            })
            .inner
        } else {
            dial(ui)
        };
        if let Some(value) = dialed {
            asked = asked.or(Some(Asked::Value((panel.write)(held.value, rank, value))));
        }
        if let Some(mark) = held.marks.get(rank).copied() {
            let named = (id, member.label);
            let gesture = keying::cell(ui, named, mark, held.open);
            asked = asked.or(gesture.map(|gesture| Asked::Key(rank, gesture)));
        }
        ui.end_row();
    }
    asked
}

/// Un réglage glissé : son membre, son identifiant, sa valeur neutre, sa
/// place, et s'il prend le pointeur.
struct Dial<'a> {
    member: &'a Member,
    id: Id,
    neutral: i32,
    place: Rect,
    enabled: bool,
}

impl Dial<'_> {
    /// Le réglage de `value` ; la valeur que le geste fini demande, encore
    /// à borner.
    fn show(&self, ui: &Ui, value: i32) -> Option<i32> {
        let sense = if self.enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let response = ui.interact(self.place, self.id, sense);
        let held: Option<f32> = ui.ctx().data(|data| data.get_temp(self.id));
        // Les valeurs du domaine tiennent dans ±40 000 : exactes en `f32`.
        #[allow(clippy::cast_precision_loss)]
        let mut shown = held.unwrap_or(value as f32);
        let mut asked = None;
        if response.dragged() {
            shown += response.drag_delta().x * self.member.per_point;
            ui.ctx().data_mut(|data| data.insert_temp(self.id, shown));
        }
        if response.drag_stopped() {
            ui.ctx().data_mut(|data| data.remove::<f32>(self.id));
            asked = Some(rounded(shown));
        }
        if response.double_clicked() {
            asked = Some(self.neutral);
        }
        self.paint(ui, &response, (rounded(shown), held.is_some()));
        asked
    }

    /// Le nombre et son unité, à l'accent pendant le geste ou hors du
    /// neutre ; et le nœud qui le dit.
    fn paint(&self, ui: &Ui, response: &Response, (value, holding): (i32, bool)) {
        let label = self.member.label;
        let enabled = response.sense.senses_drag();
        response.widget_info(|| {
            let mut info = WidgetInfo::slider(enabled, f64::from(value), label);
            info.label = Some(label.to_owned());
            info
        });
        if response.hovered() && enabled {
            let fill = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter()
                .rect_filled(response.rect.shrink(1.0), 3.0, fill);
        }
        let color = if holding || value != self.neutral {
            ACCENT
        } else {
            MUTED
        };
        ui.painter().text(
            response.rect.left_center(),
            Align2::LEFT_CENTER,
            format!("{value} {}", self.member.unit),
            egui::FontId::proportional(11.0),
            color,
        );
        let _ = response.clone().on_hover_text(HINT);
    }
}

/// `value` arrondi à l'entier le plus proche, borné bien au-delà de ce
/// que le domaine prend : [`clamped`] ramène ensuite dans les bornes.
pub(in crate::window) fn rounded(value: f32) -> i32 {
    // Borné à ±50 000 et arrondi : la conversion ne tronque rien.
    #[allow(clippy::cast_possible_truncation)]
    let whole = value.clamp(-50_000.0, 50_000.0).round() as i32;
    whole
}

/// `value` ramené dans les bornes du membre.
pub(in crate::window) fn clamped<const MIN: i32, const MAX: i32>(value: i32) -> Level<MIN, MAX> {
    match Level::new(value.clamp(MIN, MAX)) {
        Ok(level) => level,
        // `clamp` vient de le ramener dans `MIN..=MAX`.
        Err(_) => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_value_rounds_to_the_nearest_integer() {
        assert_eq!(rounded(49.4), 49);
        assert_eq!(rounded(49.6), 50);
        assert_eq!(rounded(-12.6), -13);
    }

    #[test]
    fn a_value_beyond_its_bounds_stops_at_the_bound() {
        assert_eq!(clamped::<1, 1000>(4_000).value(), 1000);
        assert_eq!(clamped::<0, 100>(-3).value(), 0);
    }
}
