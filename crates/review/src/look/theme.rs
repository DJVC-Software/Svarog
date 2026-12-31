//! Le thème du poste (SV-373) : les tons, l'accent et les marges que tous
//! les écrans partagent, posés une fois sur le style sombre d'egui plutôt
//! que repris widget par widget. L'accent est la teinte de la marque
//! (`tabs/rail.rs`) : ce qu'on choisit, ce qui a le focus, ce qu'on va
//! faire.

use egui::{Color32, CornerRadius, Stroke, Style, Theme, Vec2, Visuals, vec2};

/// La teinte de Svarog.
pub(crate) const ACCENT: Color32 = Color32::from_rgb(79, 209, 165);
/// L'accent en fond : un choix, une sélection, lisible sous un texte clair.
pub(crate) const ACCENT_DEEP: Color32 = Color32::from_rgb(30, 104, 82);
/// Les coins de tout ce qui se clique ; une case à cocher en prend autant,
/// et au-delà de 4 points elle se lirait comme un bouton radio.
const ROUND: CornerRadius = CornerRadius::same(4);

/// Pose le thème sur le style sombre de `ctx`.
pub(super) fn apply(ctx: &egui::Context) {
    ctx.style_mut_of(Theme::Dark, |style| {
        spacing(style);
        visuals(&mut style.visuals);
    });
}

/// Des cibles plus larges : un poste se mène à la souris, pas au doigt,
/// mais les boutons d'egui par défaut sont à peine plus hauts que leur
/// texte.
fn spacing(style: &mut Style) {
    let spacing = &mut style.spacing;
    spacing.item_spacing = vec2(8.0, 6.0);
    spacing.button_padding = vec2(10.0, 4.0);
    spacing.interact_size = Vec2::new(spacing.interact_size.x, 24.0);
}

fn visuals(visuals: &mut Visuals) {
    visuals.selection.bg_fill = ACCENT_DEEP;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.extreme_bg_color = Color32::from_gray(16);
    visuals.text_edit_bg_color = Some(Color32::from_gray(18));
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);
    let widgets = &mut visuals.widgets;
    for (state, fill) in [
        (&mut widgets.inactive, 46),
        (&mut widgets.hovered, 60),
        (&mut widgets.active, 72),
        (&mut widgets.open, 52),
    ] {
        state.bg_fill = Color32::from_gray(fill);
        state.weak_bg_fill = Color32::from_gray(fill);
        state.corner_radius = ROUND;
        state.expansion = 0.0;
    }
    widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(58));
    widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_gray(88));
    widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    widgets.noninteractive.corner_radius = ROUND;
}

#[cfg(test)]
mod tests {
    use egui::{Context, Theme};

    use super::{ACCENT, apply};

    #[test]
    fn a_choice_and_the_focus_take_the_accent_of_svarog() {
        let ctx = Context::default();
        apply(&ctx);
        let visuals = ctx.style_of(Theme::Dark).visuals.clone();
        assert_eq!(visuals.selection.stroke.color, ACCENT);
        assert_eq!(visuals.widgets.active.bg_stroke.color, ACCENT);
        assert!(visuals.dark_mode);
    }
}
