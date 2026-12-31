//! Le logo d'un réseau peint à l'écran : son tracé SVG rasterisé en blanc
//! à la taille exacte en pixels, puis teinté par egui. Rasterisé une fois
//! par taille, gardé par le contexte : un tableau de cent lignes ne refait
//! pas cent fois le même logo.

use egui::emath::GuiRounding as _;
use egui::{ColorImage, Context, Id, Rect, TextureHandle, TextureOptions, Ui, pos2};
use vello_cpu::color::{OpaqueColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath};
use vello_cpu::{Pixmap, RenderContext, Resources};

/// Le côté du carré où Simple Icons trace chaque logo.
const VIEW: f64 = 24.0;

/// Peint le logo `svg` de `service` dans `rect`, teinté de `color`.
pub(super) fn paint(ui: &Ui, rect: Rect, (service, svg): (&str, &str), color: egui::Color32) {
    let ppp = ui.ctx().pixels_per_point();
    // Calé sur la grille des pixels, le logo rasterisé à sa taille tombe
    // pixel pour pixel : aucun rééchantillonnage ne le floute.
    let rect = rect.round_to_pixels(ppp);
    let side = (rect.width() * ppp).round().clamp(1.0, 256.0);
    let Some(texture) = texture(ui.ctx(), service, svg, side) else {
        return;
    };
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(texture.id(), rect, uv, color);
}

/// La texture du logo à `side` pixels, rasterisée au premier besoin.
fn texture(ctx: &Context, service: &str, svg: &str, side: f32) -> Option<TextureHandle> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "un côté borné à [1, 256] par l'appelant"
    )]
    let side = side as u16;
    let id = Id::new(("network-logo", service, side));
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return Some(texture);
    }
    let image = raster(svg, side)?;
    let texture = ctx.load_texture(
        format!("logo-{service}-{side}"),
        image,
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Le tracé de `svg` rempli de blanc dans un carré de `side` pixels ;
/// rien si le fichier n'a pas de tracé lisible.
pub(super) fn raster(svg: &str, side: u16) -> Option<ColorImage> {
    let path = BezPath::from_svg(path_data(svg)?).ok()?;
    let mut context = RenderContext::new(side, side);
    context.set_transform(Affine::scale(f64::from(side) / VIEW));
    context.set_paint(OpaqueColor::<Srgb>::WHITE);
    context.fill_path(&path);
    let mut pixmap = Pixmap::new(side, side);
    context.render(&mut pixmap, &mut Resources::new());
    let square = [usize::from(side), usize::from(side)];
    Some(ColorImage::from_rgba_premultiplied(
        square,
        pixmap.data_as_u8_slice(),
    ))
}

/// L'attribut `d` du seul `<path>` d'un fichier de Simple Icons.
fn path_data(svg: &str) -> Option<&str> {
    let start = svg.find(" d=\"")? + 4;
    let length = svg.get(start..)?.find('"')?;
    svg.get(start..start + length)
}
