//! Une image de la fenêtre sans carte graphique ni écran (SV-346) : ce
//! qu'egui a tessellé, rasterisé triangle par triangle sur le processeur,
//! puis écrit en PNG.
//!
//! Le harnais d'`egui_kittest` ne rend une image qu'avec sa feature
//! `wgpu`, qui ferait entrer wgpu, naga et leurs licences dans chaque
//! barrière pour une image que seul `just capture` demande. Ici, le
//! harnais remet ses textures à un [`Painter`], qui tient le rôle de
//! `TestRenderer`, et la dernière image du harnais est rejouée par le
//! rasteriseur qui suit.
//!
//! **Ce qui est approché.** Tout se mêle en espace gamma, alpha
//! prémultiplié, comme egui-wgpu sur une surface qui n'est pas `sRGB` ;
//! l'échantillonnage est bilinéaire en gamma, quand egui-wgpu le fait en
//! linéaire. Une capture peut donc différer de l'écran de quelques
//! niveaux sur les bords lissés du texte : elle sert à voir, pas à
//! comparer des pixels (SV-248).
//!
//! **Piège : une arête partagée.** Les deux triangles d'un rectangle se
//! touchent sur sa diagonale, qui passe par le centre des pixels d'un
//! carré. Pris par les deux, ces pixels seraient mêlés deux fois, et un
//! fond translucide montrerait sa diagonale. Une arête n'est donc prise
//! que par l'un des deux triangles, selon son sens ([`owns`]).

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "des pixels : des flottants positifs arrondis vers des index et des octets bornés, et des index d'image vers des flottants"
)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error as StdError;
use std::fs::{self, File};
use std::io::BufWriter;
use std::mem;
use std::path::Path;
use std::rc::Rc;

use egui::epaint::{ClippedPrimitive, ColorImage, Primitive, Vertex};
use egui::{Color32, ImageData, Pos2, Rect, TextureId, TexturesDelta};
use egui_kittest::{Harness, TestRenderer};

/// Une couleur en gamma, alpha prémultiplié, chaque canal sur [0, 1].
type Rgba = [f32; 4];

/// Une texture d'egui telle que ses deltas l'ont laissée.
struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

/// Les textures que le harnais remet, et celles qu'il a rendues : une
/// texture libérée l'est après l'image qui la peint encore.
#[derive(Default)]
struct Store {
    textures: HashMap<TextureId, Texture>,
    freed: Vec<TextureId>,
}

/// Ce que le harnais remet de ses textures, partagé avec qui peindra sa
/// dernière image.
#[derive(Clone, Default)]
pub struct Painter(Rc<RefCell<Store>>);

impl TestRenderer for Painter {
    fn handle_delta(&mut self, delta: &mut TexturesDelta) {
        let mut store = self.0.borrow_mut();
        for id in mem::take(&mut store.freed) {
            store.textures.remove(&id);
        }
        for (id, images) in &delta.set {
            for image in images {
                let ImageData::Color(color) = &image.image;
                store.set(*id, color, image.pos);
            }
        }
        store.freed.extend(delta.free.iter().copied());
        // Appliqué : epaint refuse en debug qu'on lâche un delta non vidé.
        delta.clear();
    }
}

impl Store {
    /// Pose `image` en entier, ou en pièce à `pos` d'une texture déjà là.
    fn set(&mut self, id: TextureId, image: &ColorImage, pos: Option<[usize; 2]>) {
        let Some([left, top]) = pos else {
            let texture = Texture {
                size: image.size,
                pixels: image.pixels.clone(),
            };
            self.textures.insert(id, texture);
            return;
        };
        let Some(texture) = self.textures.get_mut(&id) else {
            return;
        };
        let [width, _] = image.size;
        for (row, line) in image.pixels.chunks(width.max(1)).enumerate() {
            let start = (top + row) * texture.size[0] + left;
            if let Some(slot) = texture.pixels.get_mut(start..start + line.len()) {
                slot.copy_from_slice(line);
            }
        }
    }
}

/// Une image peinte : ses dimensions en pixels, et ses pixels.
pub struct Picture {
    width: usize,
    height: usize,
    pixels: Vec<Rgba>,
}

impl Painter {
    /// La dernière image de `harness`, peinte sur un fond noir.
    pub fn paint<State>(&self, harness: &Harness<'_, State>) -> Picture {
        let output = harness.output();
        let ppp = output.pixels_per_point;
        let primitives = harness.ctx.tessellate(output.shapes.clone(), ppp);
        let screen = harness.ctx.content_rect();
        let mut picture = Picture::black(screen.width() * ppp, screen.height() * ppp);
        let store = self.0.borrow();
        for primitive in &primitives {
            picture.draw(&store, primitive, ppp);
        }
        picture
    }
}

impl Picture {
    fn black(width: f32, height: f32) -> Self {
        // Arrondis au pixel et positifs : la taille d'un harnais.
        let (width, height) = (width.round() as usize, height.round() as usize);
        Self {
            width,
            height,
            pixels: vec![[0.0, 0.0, 0.0, 1.0]; width * height],
        }
    }

    /// Écrit l'image en PNG dans `path`, ses dossiers créés.
    pub fn save(&self, path: &Path) -> Result<(), Box<dyn StdError>> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let file = BufWriter::new(File::create(path)?);
        let (width, height) = (u32::try_from(self.width)?, u32::try_from(self.height)?);
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let bytes: Vec<u8> = self
            .pixels
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
        encoder.write_header()?.write_image_data(&bytes)?;
        Ok(())
    }

    /// La couleur du pixel `(x, y)`, en octets.
    pub fn at(&self, x: usize, y: usize) -> Option<[u8; 3]> {
        let pixel = self.pixels.get(y * self.width + x)?;
        let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
        Some([byte(pixel[0]), byte(pixel[1]), byte(pixel[2])])
    }

    /// Un maillage, coupé à son rectangle ; un rappel de peinture n'a rien
    /// que ce rasteriseur sache peindre.
    fn draw(&mut self, store: &Store, primitive: &ClippedPrimitive, ppp: f32) {
        let Primitive::Mesh(mesh) = &primitive.primitive else {
            return;
        };
        let Some(texture) = store.textures.get(&mesh.texture_id) else {
            return;
        };
        let clip = self.clip(primitive.clip_rect, ppp);
        let vertex = |index: u32| mesh.vertices.get(index as usize).copied();
        for corners in mesh.indices.as_chunks::<3>().0 {
            if let [Some(first), Some(second), Some(third)] = corners.map(vertex) {
                let triangle = Triangle::new([first, second, third], ppp);
                self.triangle(&triangle, texture, clip);
            }
        }
    }

    /// Le rectangle de coupe en pixels entiers, borné à l'image.
    fn clip(&self, rect: Rect, ppp: f32) -> [usize; 4] {
        let pixel = |value: f32, most: usize| ((value * ppp).round().max(0.0) as usize).min(most);
        [
            pixel(rect.min.x, self.width),
            pixel(rect.min.y, self.height),
            pixel(rect.max.x, self.width),
            pixel(rect.max.y, self.height),
        ]
    }

    /// Chaque pixel dont le centre tombe dans `triangle` et dans `clip`,
    /// mêlé de la couleur que le triangle y interpole.
    fn triangle(&mut self, triangle: &Triangle, texture: &Texture, clip: [usize; 4]) {
        let Some([left, top, right, bottom]) = triangle.bounds(clip) else {
            return;
        };
        for row in top..bottom {
            for column in left..right {
                let center = Pos2::new(column as f32 + 0.5, row as f32 + 0.5);
                let Some(weights) = triangle.weights(center) else {
                    continue;
                };
                let color = triangle.shade(weights, texture);
                let pixel = &mut self.pixels[row * self.width + column];
                let keep = 1.0 - color[3];
                *pixel = [0, 1, 2, 3].map(|channel| color[channel] + pixel[channel] * keep);
            }
        }
    }
}

/// Un triangle en pixels, orienté pour que son aire soit positive.
struct Triangle {
    at: [Pos2; 3],
    vertices: [Vertex; 3],
    area: f32,
}

impl Triangle {
    fn new(vertices: [Vertex; 3], ppp: f32) -> Self {
        let mut vertices = vertices;
        let mut at = vertices.map(|vertex| Pos2::new(vertex.pos.x * ppp, vertex.pos.y * ppp));
        let mut area = edge(at[0], at[1], at[2]);
        if area < 0.0 {
            at.swap(1, 2);
            vertices.swap(1, 2);
            area = -area;
        }
        Self { at, vertices, area }
    }

    /// Le rectangle de pixels qui couvre le triangle dans `clip`, ou
    /// `None` s'il est vide ou plat.
    fn bounds(&self, [left, top, right, bottom]: [usize; 4]) -> Option<[usize; 4]> {
        if self.area <= f32::EPSILON {
            return None;
        }
        let least = |values: [f32; 3]| values.into_iter().fold(f32::MAX, f32::min);
        let most = |values: [f32; 3]| values.into_iter().fold(f32::MIN, f32::max);
        let (xs, ys) = (self.at.map(|at| at.x), self.at.map(|at| at.y));
        let bounds = [
            (least(xs).floor().max(0.0) as usize).max(left),
            (least(ys).floor().max(0.0) as usize).max(top),
            (most(xs).ceil().max(0.0) as usize).min(right),
            (most(ys).ceil().max(0.0) as usize).min(bottom),
        ];
        (bounds[0] < bounds[2] && bounds[1] < bounds[3]).then_some(bounds)
    }

    /// Les poids barycentriques de `point`, ou `None` s'il est dehors, ou
    /// sur une arête qu'un voisin prend.
    fn weights(&self, point: Pos2) -> Option<[f32; 3]> {
        let [first, second, third] = self.at;
        let sides = [(second, third), (third, first), (first, second)];
        let mut weights = [0.0; 3];
        for (slot, (from, to)) in weights.iter_mut().zip(sides) {
            let weight = edge(from, to, point);
            // Négatif : dehors ; nul : sur l'arête, que son sens attribue.
            if weight < 0.0 || (weight <= 0.0 && !owns(from, to)) {
                return None;
            }
            *slot = weight / self.area;
        }
        Some(weights)
    }

    /// La couleur du sommet interpolée, multipliée par la texture.
    fn shade(&self, weights: [f32; 3], texture: &Texture) -> Rgba {
        let mix = |pick: &dyn Fn(&Vertex) -> f32| {
            (0..3)
                .map(|i| weights[i] * pick(&self.vertices[i]))
                .sum::<f32>()
        };
        let uv = Pos2::new(mix(&|v| v.uv.x), mix(&|v| v.uv.y));
        let sampled = sample(texture, uv);
        let channel = |c: usize| mix(&|v| f32::from(v.color.to_array()[c]) / 255.0);
        [0, 1, 2, 3].map(|c| channel(c) * sampled[c])
    }
}

/// Deux fois l'aire signée de `(from, to, point)` : positive si `point`
/// est du côté intérieur de l'arête `from → to`.
fn edge(from: Pos2, to: Pos2, point: Pos2) -> f32 {
    (to.x - from.x) * (point.y - from.y) - (to.y - from.y) * (point.x - from.x)
}

/// Vrai si l'arête `from → to` prend les pixels posés dessus. Deux
/// triangles orientés pareil la parcourent en sens contraires : un seul
/// des deux sens la prend.
fn owns(from: Pos2, to: Pos2) -> bool {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    dy > 0.0 || (dy == 0.0 && dx < 0.0)
}

/// La texture en `uv`, filtrée entre ses quatre texels voisins.
fn sample(texture: &Texture, uv: Pos2) -> Rgba {
    let [width, height] = texture.size;
    let across = (uv.x * width as f32 - 0.5).max(0.0);
    let down = (uv.y * height as f32 - 0.5).max(0.0);
    let texel = |right: usize, below: usize| {
        let column = (across as usize + right).min(width.saturating_sub(1));
        let row = (down as usize + below).min(height.saturating_sub(1));
        let color = texture.pixels.get(row * width + column).copied();
        color
            .unwrap_or_default()
            .to_array()
            .map(|channel| f32::from(channel) / 255.0)
    };
    let upper = lerp(texel(0, 0), texel(1, 0), across.fract());
    let lower = lerp(texel(0, 1), texel(1, 1), across.fract());
    lerp(upper, lower, down.fract())
}

/// `from`, mené vers `to` de la part `share`.
fn lerp(from: Rgba, to: Rgba, share: f32) -> Rgba {
    [0, 1, 2, 3].map(|channel| from[channel] + (to[channel] - from[channel]) * share)
}
