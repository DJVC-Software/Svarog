//! L'aperçu de la couverture (SV-488) : l'image du moniteur réduite, les
//! bords que l'interface du réseau couvre en gris, et le titre peint
//! comme la lecture peint les siens (`overlay.rs`) — le calque même que le
//! serveur posera ([`cover_title`]), dans la police que le rendu prendra.
//!
//! **L'image est celle de la tête de lecture** : celle que le moniteur
//! montre déjà, sans seconde demande. Un instant tapé ailleurs garde
//! l'aperçu du titre et des zones, sur cette image-là.

use std::sync::Arc;

use egui::{
    Color32, ColorImage, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui,
    WidgetInfo, WidgetType, pos2, vec2,
};
use svarog_render::FontIndex;
use svarog_timeline::{
    COVER_FONTS, Cover, Glyphs, IdGen, Network, TextLayer, TextPreset, TimeRange, Timecode,
    cover_title,
};

use crate::look::ACCENT;
use crate::overlay::Overlay;

/// La plus grande largeur et hauteur de l'aperçu, en points.
const ROOM: (f32, f32) = (220.0, 180.0);
/// Le voile des zones que l'interface couvre.
const VEIL: Color32 = Color32::from_black_alpha(170);
/// Ce que l'aperçu dit de lui, aux lecteurs d'écran et aux épreuves.
const NAME: &str = "Aperçu de la couverture";

/// Les polices et l'image du titre, gardées d'une image à l'autre.
#[derive(Default)]
pub(super) struct Sketch {
    overlay: Option<Overlay>,
    title: Option<(String, TextureHandle)>,
}

impl Sketch {
    /// Les polices des titres, prises une fois.
    pub(super) fn fonts(&mut self, fonts: Option<Arc<FontIndex>>) {
        if self.overlay.is_none() {
            self.overlay = fonts.map(Overlay::new);
        }
    }

    /// L'aperçu d'un cadre de `frame` pixels pour `network`, le titre
    /// `title` posé dessus, sur l'image `shown`.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        (frame, network): ((u32, u32), Option<Network>),
        (title, shown): ((&str, TextPreset), Option<&TextureHandle>),
    ) {
        let size = fitted(frame);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Image, true, NAME));
        let painter = ui.painter_at(rect);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        match shown {
            Some(texture) => {
                painter.image(texture.id(), rect, whole, Color32::WHITE);
            }
            None => {
                painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
            }
        }
        if let Some(network) = network {
            veiled(&painter, rect, network);
        }
        #[expect(clippy::cast_precision_loss, reason = "une largeur de cadre")]
        let scale = rect.width() / frame.0.max(1) as f32;
        if let Some(layer) = self.layer(title, network, frame) {
            self.titled(ui, (&layer, frame), (rect, scale));
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    }

    /// Le calque du titre, que le serveur posera ; `None` sans titre.
    fn layer(
        &self,
        (title, preset): (&str, TextPreset),
        network: Option<Network>,
        frame: (u32, u32),
    ) -> Option<TextLayer> {
        if title.is_empty() {
            return None;
        }
        let fonts = self.overlay.as_ref().and_then(Overlay::fonts);
        let font = fonts.as_deref().map_or(COVER_FONTS[0], |fonts| {
            COVER_FONTS
                .into_iter()
                .find(|family| fonts.resolve(family).is_some())
                .unwrap_or(COVER_FONTS[0])
        });
        let face = fonts
            .as_deref()
            .and_then(|fonts| fonts.metrics(font, title));
        let cover = Cover {
            title,
            preset,
            font,
            glyphs: face.as_ref().map(|face| Glyphs {
                units_per_em: face.units_per_em,
                advances: &face.advances,
            }),
            network,
            frame,
        };
        let range = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1).ok()?).ok()?;
        cover_title(&cover, IdGen::new().fresh().ok()?, range).ok()
    }

    /// Le titre `layer` peint et posé dans `rect`, à `scale` points par
    /// pixel du cadre de `frame` pixels.
    fn titled(
        &mut self,
        ui: &Ui,
        (layer, frame): (&TextLayer, (u32, u32)),
        (rect, scale): (Rect, f32),
    ) {
        let Some((key, sprite)) = self.overlay.as_mut().and_then(|it| it.sprite(layer, frame))
        else {
            return;
        };
        let outdated = self.title.as_ref().is_none_or(|(kept, _)| *kept != key);
        if outdated {
            let image = ColorImage::from_rgba_premultiplied(sprite.size, &sprite.rgba);
            let texture =
                ui.ctx()
                    .load_texture("titre de la couverture", image, TextureOptions::LINEAR);
            self.title = Some((key, texture));
        }
        let Some((_, texture)) = &self.title else {
            return;
        };
        #[expect(clippy::cast_possible_truncation, reason = "des coordonnées d'écran")]
        let origin = vec2(sprite.origin.0 as f32, sprite.origin.1 as f32);
        #[expect(clippy::cast_precision_loss, reason = "une taille d'image")]
        let size = vec2(sprite.size[0] as f32, sprite.size[1] as f32);
        let placed = Rect::from_min_size(rect.min + origin * scale, size * scale);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter_at(rect)
            .image(texture.id(), placed, whole, Color32::WHITE);
    }
}

/// La taille de l'aperçu d'un cadre de `frame` pixels, au plus [`ROOM`].
#[expect(clippy::cast_precision_loss, reason = "des tailles de cadre")]
fn fitted((width, height): (u32, u32)) -> egui::Vec2 {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (ROOM.0 / width).min(ROOM.1 / height);
    vec2(width * scale, height * scale)
}

/// Les bords que l'interface de `network` couvre, voilés dans `rect`.
#[expect(clippy::cast_precision_loss, reason = "des pour cent")]
fn veiled(painter: &egui::Painter, rect: Rect, network: Network) {
    let area = network.safe_area();
    let at = |x: i64, y: i64| {
        pos2(
            rect.left() + rect.width() * x as f32 / 100.0,
            rect.top() + rect.height() * y as f32 / 100.0,
        )
    };
    let (left, top) = (area.x, area.y);
    let (right, bottom) = (area.x + area.w, area.y + area.h);
    let bands = [
        Rect::from_min_max(at(0, 0), at(100, top)),
        Rect::from_min_max(at(0, bottom), at(100, 100)),
        Rect::from_min_max(at(right, top), at(100, bottom)),
        Rect::from_min_max(at(0, top), at(left, bottom)),
    ];
    for band in bands {
        if band.width() > 0.0 && band.height() > 0.0 {
            painter.rect_filled(band, 0.0, VEIL);
        }
    }
}
