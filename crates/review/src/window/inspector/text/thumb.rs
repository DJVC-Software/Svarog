//! Une vignette de modèle (SV-423) : un « Aa » dessiné dans le style que
//! le domaine calcule pour ce modèle à la taille de la vignette — fond,
//! ombre, contour, gras —, et son nom dessous. Le contour se dessine en
//! répétant les glyphes autour d'eux, le gras en les doublant d'un
//! demi-point, comme le rendu les simule (`compile/text/pass.rs`).

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, WidgetType, vec2,
};
use svarog_timeline::{Align, Finish, Rgba, TextPreset, TextStyle};

use crate::look::ACCENT;
use crate::window::style::{HOVER_EDGE, IDLE_EDGE, MUTED};

/// La taille d'une vignette, en points : trois par rangée dans
/// l'inspecteur de largeur par défaut.
const SIZE: [f32; 2] = [72.0, 52.0];
/// Le corps du « Aa », en pixels du domaine comme en points.
const BODY: u16 = 22;
/// Les huit directions où le contour répète les glyphes.
const AROUND: [(f32, f32); 8] = [
    (-1.0, -1.0),
    (0.0, -1.0),
    (1.0, -1.0),
    (-1.0, 0.0),
    (1.0, 0.0),
    (-1.0, 1.0),
    (0.0, 1.0),
    (1.0, 1.0),
];

/// La taille d'une vignette du panneau « Texte » (SV-426), deux par
/// rangée dans le panneau de gauche.
const TILE: [f32; 2] = [112.0, 64.0];

/// La vignette de `preset`, cliquable.
pub(in crate::window::inspector) fn show(ui: &mut Ui, preset: TextPreset) -> Response {
    let hint = format!("Appliquer le modèle « {} »", name(preset));
    draw(ui, preset, (SIZE, Sense::click()), &hint)
}

/// La vignette de `preset` du panneau « Texte » (SV-426), qui se clique
/// et se glisse.
pub(in crate::window) fn tile(ui: &mut Ui, preset: TextPreset) -> Response {
    let hint = "Poser à la tête de lecture, ou glisser sur la timeline";
    draw(ui, preset, (TILE, Sense::click_and_drag()), hint)
}

/// La vignette de `preset`, de taille et de sens `(size, sense)`, sous
/// l'infobulle `hint`.
fn draw(ui: &mut Ui, preset: TextPreset, (size, sense): ([f32; 2], Sense), hint: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size[0], size[1]), sense);
    let name = name(preset);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    let painter = ui.painter_at(rect);
    let edge = if response.hovered() && enabled {
        HOVER_EDGE
    } else {
        IDLE_EDGE
    };
    let fill = ui.visuals().extreme_bg_color;
    painter.rect(
        rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let style = preset.apply(&sample());
    sample_text(&painter, &style, rect.center() - vec2(0.0, 7.0));
    let under = Rect::from_min_max(rect.left_bottom() - vec2(0.0, 15.0), rect.right_bottom());
    let ink = if response.hovered() && enabled {
        ACCENT
    } else {
        MUTED
    };
    painter.text(
        under.center(),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(10.0),
        ink,
    );
    response.on_hover_text(hint)
}

/// Le style de départ d'une vignette : blanc, rien d'autre.
fn sample() -> TextStyle {
    TextStyle {
        font_family: String::new(),
        size_px: BODY,
        color: Rgba {
            r: 0xff,
            g: 0xff,
            b: 0xff,
            a: 0xff,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: Finish::default(),
    }
}

/// « Aa » centré en `at`, dans `style`.
fn sample_text(painter: &Painter, style: &TextStyle, at: Pos2) {
    let font = FontId::proportional(f32::from(style.size_px));
    let galley = painter.layout_no_wrap("Aa".to_owned(), font, Color32::WHITE);
    let top_left = at - galley.size() / 2.0;
    if let Some(background) = style.background {
        let padding = f32::from(style.finish.box_padding_px).min(6.0);
        let box_rect = Rect::from_min_size(top_left, galley.size()).expand(padding);
        painter.rect_filled(box_rect, 2.0, color(background));
    }
    let glyphs = |offset: egui::Vec2, ink: Rgba| {
        painter.galley_with_override_text_color(top_left + offset, galley.clone(), color(ink));
    };
    if let Some(shadow) = style.finish.shadow {
        let offset = vec2(
            f32::from(shadow.offset_x_px).clamp(-3.0, 3.0),
            f32::from(shadow.offset_y_px).clamp(-3.0, 3.0),
        );
        glyphs(offset, shadow.color);
    }
    if let Some(outline) = style.outline {
        let width = f32::from(outline.width_px).clamp(1.0, 2.0);
        for (x, y) in AROUND {
            glyphs(vec2(x, y) * width, outline.color);
        }
    }
    glyphs(vec2(0.0, 0.0), style.color);
    if style.finish.bold {
        glyphs(vec2(0.6, 0.0), style.color);
    }
}

/// Une couleur du domaine, dans celles d'egui.
fn color(rgba: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(rgba.r, rgba.g, rgba.b, rgba.a)
}

/// Le nom d'un modèle, tel que la carte le montre ; la couverture de
/// l'export le reprend (SV-488).
pub(in crate::window) const fn name(preset: TextPreset) -> &'static str {
    match preset {
        TextPreset::Tiktok => "TikTok",
        TextPreset::Neon => "Néon",
        TextPreset::ClassicSubtitle => "Sous-titre",
        TextPreset::YoutubeTitle => "YouTube",
        TextPreset::Minimal => "Minimal",
        TextPreset::Episode => "Épisode",
        TextPreset::Badge => "Étiquette",
        TextPreset::Pill => "Gélule",
    }
}
