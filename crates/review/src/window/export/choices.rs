//! Les choix du panneau d'export : la case des bandes, et un bouton radio
//! par préréglage publié, nommé en clair.

use egui::Ui;

use super::{LETTERBOX, LETTERBOX_HINT};

/// La case des bandes, sous le fichier, sans libellé à gauche.
pub(super) fn bands(ui: &mut Ui, letterbox: &mut bool, free: bool) {
    ui.label("");
    let boxed = egui::Checkbox::new(letterbox, LETTERBOX);
    ui.add_enabled(free, boxed).on_hover_text(LETTERBOX_HINT);
    ui.end_row();
}

/// Un bouton radio par préréglage publié, `chosen` celui qui est coché.
pub(super) fn choices(ui: &mut Ui, chosen: &mut Option<String>, presets: &[String]) {
    ui.vertical(|ui| {
        for preset in presets {
            ui.radio_value(chosen, Some(preset.clone()), named(preset))
                .on_hover_text(preset.as_str());
        }
    });
}

/// Le réseau ou l'usage d'un préréglage, en clair ; le nom du schéma pour
/// un préréglage que la fenêtre ne connaît pas encore, qui reste offert.
fn named(preset: &str) -> &str {
    match preset {
        "tiktok" => "TikTok · 1080 × 1920",
        "reels" => "Instagram Reels · 1080 × 1920",
        "shorts" => "YouTube Shorts · 1080 × 1920",
        "square_1080" => "Carré · 1080 × 1080",
        "youtube_1080p" => "YouTube · 1080p",
        "youtube_2160p" => "YouTube · 4K",
        "prores_proxy" => "ProRes proxy · montage",
        other => other,
    }
}
