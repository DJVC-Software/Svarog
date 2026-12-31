//! Ce que la fenêtre porte avant tout contenu : le thème sombre, ses tons
//! et son accent (`look/theme.rs`), les teintes des graphiques
//! (`look/chart.rs`), et la police du poste.
//!
//! **Le contexte garde aussi la famille de la police** (SV-351) : celle
//! d'un titre que la fenêtre pose, dont elle sait ainsi que le poste la
//! porte. Gardée par le contexte et non passée à la fenêtre : seul le
//! binaire connaît la police, qu'il remet à egui avant toute image, et le
//! contexte va partout où une fenêtre se dessine, quel que soit ce qui l'a
//! construite.

mod chart;
mod theme;

pub(crate) use chart::ENGAGEMENT;
pub(crate) use theme::{ACCENT, ACCENT_DEEP};

use std::sync::Arc;

use egui::{Context, FontData, FontDefinitions, FontFamily, Id, ThemePreference};

use crate::font::SystemFont;

/// La famille de la police que [`apply`] a posée, telle que le contexte la
/// garde : sous `Id::NULL`, qu'egui réserve à ce qui n'appartient à aucun
/// widget, et sous un type à elle, que rien d'autre ne lit.
#[derive(Clone, Copy)]
struct Family(&'static str);

/// Pose le thème sombre et la police du poste sur `ctx`, pour la passe
/// suivante, et sa famille, que la fenêtre lit pour ses titres.
///
/// Sombre même sur un poste en thème clair : la préférence d'egui par
/// défaut est celle du système, qu'eframe lui transmet à chaque passe.
pub fn apply(ctx: &Context, font: SystemFont) {
    ctx.set_theme(ThemePreference::Dark);
    theme::apply(ctx);
    name(ctx, font.family);
    ctx.set_fonts(definitions(font));
}

/// Pose `family` comme la famille de la police que `ctx` dessine.
pub(crate) fn name(ctx: &Context, family: &'static str) {
    ctx.data_mut(|data| data.insert_temp(Id::NULL, Family(family)));
}

/// La famille de la police que `ctx` dessine ; `None` tant qu'aucune n'y
/// est posée.
pub(crate) fn family(ctx: &Context) -> Option<&'static str> {
    ctx.data(|data| data.get_temp::<Family>(Id::NULL))
        .map(|Family(family)| family)
}

/// La police du poste, seule, sous les deux familles d'egui. La famille à
/// chasse fixe la reçoit aussi : laissée vide, tout texte posé en chasse
/// fixe s'afficherait sans un glyphe, sans erreur.
fn definitions(font: SystemFont) -> FontDefinitions {
    let SystemFont { family, bytes, .. } = font;
    let mut definitions = FontDefinitions::empty();
    definitions
        .font_data
        .insert(family.to_owned(), Arc::new(FontData::from_owned(bytes)));
    for slot in [FontFamily::Proportional, FontFamily::Monospace] {
        definitions.families.insert(slot, vec![family.to_owned()]);
    }
    definitions
}

#[cfg(test)]
mod tests {
    use egui::{RawInput, Theme};

    use super::*;
    use crate::font::tests::bare_font;

    fn font() -> SystemFont {
        SystemFont {
            family: "Segoe UI",
            bytes: bare_font(0),
            index: std::sync::Arc::default(),
        }
    }

    /// Une passe d'egui sur un poste en thème clair, qui charge ce que
    /// [`apply`] a posé.
    fn pass_on_a_light_system(ctx: &Context) {
        let light = RawInput {
            system_theme: Some(Theme::Light),
            ..RawInput::default()
        };
        // Rien n'est dessiné : seul l'état du contexte après la passe est
        // lu. L'atlas de la police part pourtant en delta de textures, et
        // epaint panique en debug sur un delta abandonné : aucune carte
        // graphique ne le recevra ici.
        ctx.run_ui(light, |_| {}).textures_delta.clear();
    }

    #[test]
    fn the_window_is_dark_on_a_system_in_light_mode() {
        let ctx = Context::default();
        apply(&ctx, font());
        pass_on_a_light_system(&ctx);
        assert_eq!(ctx.theme(), Theme::Dark);
    }

    #[test]
    fn the_system_font_serves_both_families_and_nothing_else() {
        let ctx = Context::default();
        apply(&ctx, font());
        pass_on_a_light_system(&ctx);
        let (names, families) = ctx.fonts(|fonts| {
            let definitions = fonts.definitions();
            let names: Vec<String> = definitions.font_data.keys().cloned().collect();
            (names, definitions.families.clone())
        });
        assert_eq!(names, ["Segoe UI"]);
        for slot in [FontFamily::Proportional, FontFamily::Monospace] {
            assert_eq!(
                families.get(&slot),
                Some(&vec!["Segoe UI".to_owned()]),
                "{slot:?}"
            );
        }
    }

    /// Le contexte dit la famille de la police qu'[`apply`] y a posée, une
    /// famille qu'aucun poste ne porte comprise ; rien avant.
    ///
    /// La mutation qu'il tue : la famille jamais posée, et la fenêtre sans
    /// police pour ses titres.
    #[test]
    fn the_context_tells_the_family_of_the_font_apply_installed() {
        let ctx = Context::default();
        assert_eq!(family(&ctx), None);
        let font = SystemFont {
            family: "Famille d'épreuve",
            bytes: bare_font(1),
            index: std::sync::Arc::default(),
        };
        apply(&ctx, font);
        assert_eq!(family(&ctx), Some("Famille d'épreuve"));
    }
}
