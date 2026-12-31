//! Les titres que le moniteur pose sur l'image de la lecture (SV-470).
//!
//! **Les morceaux de la lecture sont rendus sans eux** (`client/play.rs`,
//! `live_text`) : le moniteur pose chaque calque visible sur l'image
//! décodée, à son instant, par le dessin de `overlay.rs`, et le texte que
//! l'on tape dès la frappe. Un titre changé se voit à l'image suivante,
//! sans rien rendre.
//!
//! **Les sous-titres de la langue lue s'y posent aussi** (SV-479), par-dessus
//! les titres comme le filtre `subtitles` après `drawtext` : les morceaux
//! n'en portent jamais, sauf les répliques que le serveur incruste à la
//! demande de la fenêtre (`captions.rs`).
//!
//! **Seulement sur une image de la lecture** dont le serveur dit les titres
//! ôtés (`texts`) : l'image fixe du moniteur, rendue par le serveur, les
//! porte déjà, et un serveur d'avant ce ticket aussi.
//!
//! **Ses gestes se jouent sur son image** : l'opacité la teinte, le corps
//! la grandit autour de son ancre, le glissé la déplace, comme
//! `drawtext` le fait de ses expressions (`render/compile/text/moment.rs`).
//! Le contour et la marge du fond grandissent avec elle, quand `drawtext`
//! les garde : un écart de quelques pixels, le temps d'un saut.

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Color32, ColorImage, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2};
use svarog_render::FontIndex;
use svarog_timeline::Timecode;

use super::Feed;
use super::Screen;
use crate::domain::{Desk, ItemId, Reading, Shot};
use crate::overlay::{Captioned, Drawn, Overlay, Shown, drawn_at};
use crate::window::Window;

/// Le dessin des titres et leurs textures, gardés d'une image à l'autre.
#[derive(Default)]
pub(super) struct Titles {
    pub(super) overlay: Overlay,
    textures: HashMap<String, TextureHandle>,
}

// À la main : une texture d'egui n'écrit rien d'elle-même ; leur nombre
// suffit.
impl std::fmt::Debug for Titles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Titles")
            .field("overlay", &self.overlay)
            .field("textures", &self.textures.len())
            .finish()
    }
}

impl Window {
    /// Les titres de la lecture dessinés dans les polices de `fonts`
    /// (SV-470) ; sans elles, la fenêtre n'en dessine aucun.
    pub fn draw_titles(&mut self, fonts: Arc<FontIndex>) {
        self.screen.titles.overlay = Overlay::new(fonts);
    }
}

/// L'image `seen` dans `inner`, et, sur une image de la lecture, les
/// titres (SV-470) et les sous-titres (SV-479) que le moniteur y pose.
pub(super) fn pictured(
    ui: &mut Ui,
    desk: &Desk,
    screen: &mut Screen,
    (inner, feed, (shot, key)): (Rect, &Feed<'_>, (&Shot, (bool, u64))),
) {
    super::picture(ui, screen, inner, (shot, key));
    if key.0 {
        let fitted = (super::fit(inner, shot), shot.at);
        let shown = (desk, feed.tape.reading, feed.draft);
        paint(ui, screen, fitted, shown);
    }
}

/// Les titres de la scène de `desk` posés sur l'image de l'instant `at`,
/// montrée dans `fitted`, si la lecture `reading` les a ôtés de ses
/// morceaux, le texte en cours de frappe, `draft`, à la place du sien ;
/// puis les sous-titres de la langue lue.
pub(super) fn paint(
    ui: &Ui,
    screen: &mut Screen,
    (fitted, at): (Rect, Timecode),
    (desk, reading, draft): (&Desk, &Reading, Option<(&ItemId, &str)>),
) {
    let Reading::Rolling { reel, .. } = reading else {
        return;
    };
    let scene = desk.scene();
    let frame = scene.facts().resolution;
    let titles = &mut screen.titles;
    let mut drawn = Vec::new();
    if let (Some(kept), true) = (&reel.texts, titles.overlay.live()) {
        let skipped: Vec<String> = kept.iter().map(|it| it.clip.clone()).collect();
        let shown = Shown {
            scene,
            at,
            skipped: &skipped,
            draft,
        };
        drawn = drawn_at(&mut titles.overlay, &shown);
    }
    if let Some(subtitles) = desk.subtitles() {
        let captioned = Captioned {
            subtitles,
            at,
            served: &reel.captions,
        };
        let size = (frame.width, frame.height);
        drawn.extend(titles.overlay.captions(&captioned, size));
    }
    #[expect(clippy::cast_precision_loss, reason = "une largeur de cadre")]
    let scale = fitted.width() / frame.width.max(1) as f32;
    let keys: Vec<String> = drawn.iter().map(|title| title.key.clone()).collect();
    for title in &drawn {
        let texture = titles.texture(ui, title);
        let (rect, tint) = placed(title, (fitted, scale), (frame.width, frame.height));
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(texture.id(), rect, uv, tint);
    }
    titles.overlay.keep(&keys);
    titles.textures.retain(|key, _| keys.contains(key));
}

impl Titles {
    /// La texture de `title`, chargée la première fois.
    fn texture(&mut self, ui: &Ui, title: &Drawn) -> TextureHandle {
        self.textures
            .entry(title.key.clone())
            .or_insert_with(|| {
                let sprite = &title.sprite;
                let image = ColorImage::from_rgba_premultiplied(sprite.size, &sprite.rgba);
                ui.ctx()
                    .load_texture("titre de la lecture", image, TextureOptions::LINEAR)
            })
            .clone()
    }
}

/// Où `title` se pose à l'écran, l'image du cadre de `frame` pixels étant
/// montrée dans `fitted` à `scale` points par pixel, et sa teinte.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "des coordonnées d'écran, une opacité bornée"
)]
fn placed(title: &Drawn, (fitted, scale): (Rect, f32), frame: (u32, u32)) -> (Rect, Color32) {
    let moment = title.moment;
    let grow = moment.scale;
    let (ax, ay) = title.anchor;
    let (ox, oy) = title.sprite.origin;
    let shift = (
        moment.dx * f64::from(frame.0),
        moment.dy * f64::from(frame.1),
    );
    let left = ax + (ox - ax) * grow + shift.0;
    let top = ay + (oy - ay) * grow + shift.1;
    #[expect(clippy::cast_precision_loss, reason = "une taille d'image")]
    let size = vec2(title.sprite.size[0] as f32, title.sprite.size[1] as f32) * grow as f32;
    let min = fitted.min + vec2(left as f32, top as f32) * scale;
    let alpha = (moment.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        Rect::from_min_size(min, size * scale),
        Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha),
    )
}
