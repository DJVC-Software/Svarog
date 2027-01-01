//! Une ligne du panneau des médias (SV-410) : la vignette du média, son
//! nom, puis l'icône et le nom de sa nature et sa durée, comme le panneau
//! Projet de Premiere ou les médias de `CapCut`.
//!
//! **La vignette passe par l'album de la timeline** (SV-395) : l'image du
//! début du média, la même que la première case de ses clips, qu'aucune
//! ligne n'attend ; absente, la case reste sombre. Un son n'a pas d'image à
//! demander : sa case porte une onde tracée.
//!
//! **La nature se lit au nom du fichier** : la scène ne dit d'un média que
//! son nom et sa durée, et la description (`media_info`) ne part qu'au
//! clic. Une extension inconnue se dit « fichier ». Une image fixe a une
//! durée nominale (SV-401), qui ne dit rien : la ligne dit « image ». Un
//! média généré se lit à son générateur (SV-513, `made.rs`).

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui,
    WidgetInfo, WidgetType, pos2, vec2,
};
use svarog_timeline::Timecode;

use super::super::timeline::labeled;
use super::made;
use crate::album::Album;
use crate::domain::{Glance, Medium};
use crate::look::ACCENT;

/// La hauteur d'une ligne.
const HEIGHT: f32 = 46.0;
/// La taille d'une vignette, au rapport 16:9.
const THUMB: [f32; 2] = [64.0, 36.0];
const NAME: Color32 = Color32::from_gray(225);
const MUTED: Color32 = Color32::from_gray(140);
const CASE: Color32 = Color32::from_gray(18);

/// La nature d'un média.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Video,
    Audio,
    Image,
    Other,
}

impl Kind {
    /// La nature que le nom `name` dit, par son extension.
    pub(super) fn of(name: &str) -> Self {
        let extension = name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .unwrap_or_default();
        match extension.as_str() {
            "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "mxf" | "mts" => Self::Video,
            "wav" | "mp3" | "aac" | "m4a" | "flac" | "ogg" | "opus" | "aiff" => Self::Audio,
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" => Self::Image,
            _ => Self::Other,
        }
    }

    /// Le nom de la nature.
    const fn name(self) -> &'static str {
        match self {
            Self::Video => "vidéo",
            Self::Audio => "son",
            Self::Image => "image",
            Self::Other => "fichier",
        }
    }

    /// Sa teinte, celle de sa piste sur la timeline.
    const fn tint(self) -> Color32 {
        match self {
            Self::Video => Color32::from_rgb(90, 140, 230),
            Self::Audio => Color32::from_rgb(70, 190, 120),
            Self::Image => Color32::from_rgb(200, 150, 80),
            Self::Other => Color32::from_gray(150),
        }
    }
}

/// Ce qu'une ligne dit sous le nom : la nature et la durée, ou la nature
/// seule pour une image.
pub(super) fn detail(kind: Kind, duration: Timecode) -> String {
    if kind == Kind::Image {
        kind.name().to_owned()
    } else {
        format!("{} · {duration}", kind.name())
    }
}

/// La ligne de `medium`, `picked` s'il est choisi, sa vignette lue de
/// `album` ; sa réponse, qui se clique et se glisse.
pub(super) fn show(ui: &mut Ui, medium: &Medium, picked: bool, album: &Album) -> Response {
    let name = medium.name.as_deref().unwrap_or(&medium.id);
    let kind = made::kind(medium);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, picked, name));
    let painter = ui.painter();
    let back = if picked {
        ACCENT.gamma_multiply(0.16)
    } else if response.hovered() {
        Color32::WHITE.gamma_multiply(0.05)
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, CornerRadius::same(6), back);
    let case = Rect::from_min_size(rect.left_top() + vec2(5.0, 5.0), vec2(THUMB[0], THUMB[1]));
    thumbnail(ui, case, medium, album);
    let left = case.right() + 10.0;
    let top = pos2(left, rect.top() + 8.0);
    let room = rect.right() - left - 6.0;
    let font = FontId::proportional(13.0);
    let shown = fitted(painter, name, &font, room);
    painter.text(
        top,
        Align2::LEFT_TOP,
        shown,
        font,
        if picked { ACCENT } else { NAME },
    );
    let below = pos2(left + 14.0, rect.bottom() - 9.0);
    glyph(painter, pos2(left + 5.0, below.y - 6.0), kind);
    let said = made::said(medium);
    let drawn = painter.text(
        below,
        Align2::LEFT_BOTTOM,
        &said,
        FontId::proportional(11.0),
        MUTED,
    );
    labeled(ui, ui.id().with(("medium", &medium.id)), drawn, &said);
    response.on_hover_text(name)
}

/// La vignette dans `case` : l'image du début, ou l'onde d'un son.
fn thumbnail(ui: &Ui, case: Rect, medium: &Medium, album: &Album) {
    let kind = made::kind(medium);
    let painter = ui.painter();
    painter.rect_filled(case, CornerRadius::same(4), CASE);
    if kind == Kind::Audio {
        wave(painter, case, kind.tint());
        return;
    }
    let glance = Glance::Still {
        media: medium.id.clone(),
        at: Timecode::ZERO,
    };
    if let Some(texture) = album.still(ui.ctx(), &glance) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(
            texture.id(),
            fit(case, texture.size_vec2()),
            uv,
            Color32::WHITE,
        );
    }
}

/// Le plus grand rectangle de `case` au rapport de `size`, centré.
fn fit(case: Rect, size: egui::Vec2) -> Rect {
    let ratio = size.x / size.y.max(1.0);
    let width = case.width().min(case.height() * ratio);
    Rect::from_center_size(case.center(), vec2(width, width / ratio))
}

/// Une onde tracée dans `case`, des barres de hauteurs fixes.
fn wave(painter: &Painter, case: Rect, tint: Color32) {
    const BARS: [f32; 11] = [0.3, 0.6, 0.9, 0.5, 0.8, 1.0, 0.7, 0.4, 0.85, 0.55, 0.3];
    let step = case.width() / 13.0;
    for (rank, height) in (1u8..).zip(BARS) {
        let x = case.left() + step * f32::from(rank);
        let half = case.height() * 0.38 * height;
        let y = case.center().y;
        painter.line_segment(
            [pos2(x, y - half), pos2(x, y + half)],
            Stroke::new(2.0, tint),
        );
    }
}

/// L'icône de la nature, centrée en `at` : une caméra, une note, un
/// paysage, une feuille.
fn glyph(painter: &Painter, at: Pos2, kind: Kind) {
    let tint = kind.tint();
    let line = Stroke::new(1.3, tint);
    match kind {
        Kind::Video => {
            let body = Rect::from_center_size(at + vec2(-1.5, 0.0), vec2(7.0, 6.0));
            painter.rect_filled(body, CornerRadius::same(1), tint);
            let lens = vec![
                at + vec2(2.0, 0.0),
                at + vec2(5.0, -2.5),
                at + vec2(5.0, 2.5),
            ];
            painter.add(Shape::convex_polygon(lens, tint, Stroke::NONE));
        }
        Kind::Audio => {
            painter.circle_filled(at + vec2(-2.0, 3.0), 2.0, tint);
            painter.line_segment([at + vec2(-0.2, 3.0), at + vec2(-0.2, -4.0)], line);
            painter.line_segment([at + vec2(-0.2, -4.0), at + vec2(3.5, -2.5)], line);
        }
        Kind::Image => {
            let frame = Rect::from_center_size(at, vec2(10.0, 8.0));
            painter.rect_stroke(frame, CornerRadius::same(1), line, egui::StrokeKind::Inside);
            let hill = vec![
                at + vec2(-4.0, 3.0),
                at + vec2(-1.0, -1.0),
                at + vec2(2.0, 3.0),
            ];
            painter.add(Shape::convex_polygon(hill, tint, Stroke::NONE));
        }
        Kind::Other => {
            let sheet = Rect::from_center_size(at, vec2(7.0, 9.0));
            painter.rect_stroke(sheet, CornerRadius::same(1), line, egui::StrokeKind::Inside);
        }
    }
}

/// `text` tel qu'il tient en `room` points, coupé d'un « … » sinon.
fn fitted(painter: &Painter, text: &str, font: &FontId, room: f32) -> String {
    let width = |text: &str| {
        painter
            .layout_no_wrap(text.to_owned(), font.clone(), NAME)
            .size()
            .x
    };
    if width(text) <= room {
        return text.to_owned();
    }
    let mut kept: Vec<char> = text.chars().collect();
    while !kept.is_empty() && width(&format!("{}…", kept.iter().collect::<String>())) > room {
        kept.pop();
    }
    format!("{}…", kept.into_iter().collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_of_a_medium_is_read_from_its_extension_whatever_its_case() {
        assert_eq!(Kind::of("plan1.MP4"), Kind::Video);
        assert_eq!(Kind::of("voix.wav"), Kind::Audio);
        assert_eq!(Kind::of("logo.png"), Kind::Image);
        assert_eq!(Kind::of("notes"), Kind::Other);
    }

    #[test]
    fn an_image_says_image_instead_of_its_nominal_duration() {
        let day = Timecode::new(86_400, 1).unwrap_or(Timecode::ZERO);
        assert_eq!(detail(Kind::Image, day), "image");
        assert_eq!(detail(Kind::Audio, Timecode::ZERO), "son · 00:00:00.000");
    }
}
