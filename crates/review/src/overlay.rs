//! Les titres que la fenêtre dessine elle-même pendant la lecture (SV-470).
//!
//! **Les morceaux de la lecture se rendent sans eux** : le serveur en ôte
//! les calques que la fenêtre sait dessiner (`mcp/…/play/letters.rs`), si
//! bien qu'un titre tapé, déplacé, ajouté ou retiré ne rend plus rien. La
//! fenêtre pose chaque calque visible par-dessus l'image décodée, à chaque
//! image, depuis la scène qu'elle tient — et depuis le texte en cours de
//! frappe, avant même qu'il parte.
//!
//! **Le dessin suit le rendu** : le plan du calque vient du rendu même
//! ([`text_plan`]), sa mise en page reproduit celle de `drawtext`
//! (`layout.rs`), sa peinture l'ordre de ses nœuds (`paint.rs`). L'écart au
//! rendu de ffmpeg est mesuré (`tests/fidelity.rs`).
//!
//! **Une image par calque, gardée** tant que son texte, son style et sa
//! place ne changent pas : ses gestes (fondu, saut, glissé) se jouent sur
//! elle à chaque image, sans repeindre (`frame.rs`). Ce que la fenêtre ne
//! dessine pas — la machine à écrire — reste dans l'image du serveur.

mod blur;
mod caption;
mod face;
mod frame;
mod layout;
mod paint;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use svarog_render::{FontIndex, text_plan};
use svarog_timeline::{Anchor, TextLayer};

use self::face::Face;
use self::layout::{Setting, lay};
use self::paint::{Canvas, paint};

pub(crate) use self::caption::Captioned;
pub(crate) use self::frame::{Drawn, Shown, drawn_at};
pub(crate) use self::paint::Sprite;

/// Les polices et les images des titres, gardées d'une image à l'autre.
#[derive(Debug, Default)]
pub(crate) struct Overlay {
    fonts: Option<Arc<FontIndex>>,
    faces: HashMap<PathBuf, Option<Arc<Face>>>,
    sprites: HashMap<String, Option<Arc<Sprite>>>,
    /// Le plan des sous-titres de la langue lue (SV-479).
    captions: caption::Kept,
}

impl Overlay {
    /// Les titres dessinés dans les polices de `fonts`.
    pub(crate) fn new(fonts: Arc<FontIndex>) -> Self {
        Self {
            fonts: Some(fonts),
            ..Self::default()
        }
    }

    /// Les polices des titres, que l'aperçu de la couverture reprend
    /// (SV-488).
    pub(crate) fn fonts(&self) -> Option<Arc<FontIndex>> {
        self.fonts.clone()
    }

    /// Vrai si la fenêtre a de quoi dessiner les titres : sans polices, ils
    /// restent à l'image du serveur.
    pub(crate) const fn live(&self) -> bool {
        self.fonts.is_some()
    }

    /// L'image de `layer` dans un cadre de `frame` pixels, et sa clé ;
    /// `None` si sa police ne se trouve pas ou ne se lit pas.
    pub(crate) fn sprite(
        &mut self,
        layer: &TextLayer,
        frame: (u32, u32),
    ) -> Option<(String, Arc<Sprite>)> {
        let key = key(layer, frame);
        if let Some(kept) = self.sprites.get(&key) {
            return kept.clone().map(|sprite| (key, sprite));
        }
        let painted = self.painted(layer, frame).map(Arc::new);
        self.sprites.insert(key.clone(), painted.clone());
        painted.map(|sprite| (key, sprite))
    }

    /// Oublie les images dont la clé n'est pas dans `kept`.
    pub(crate) fn keep(&mut self, kept: &[String]) {
        self.sprites.retain(|key, _| kept.contains(key));
    }

    fn painted(&mut self, layer: &TextLayer, frame: (u32, u32)) -> Option<Sprite> {
        let plan = text_plan(layer, self.fonts.as_deref()?).ok()?;
        let face = self.face(&plan.font)?;
        let style = &plan.layer.style;
        let setting = Setting {
            size: f64::from(style.size_px),
            align: style.align,
            spacing: f64::from(style.finish.line_spacing_px),
        };
        let laid = lay(&face, plan.layer.content(), setting);
        let block = block(&plan.layer, frame, (laid.width, laid.height));
        paint(&Canvas {
            plan: &plan,
            laid: &laid,
            block,
        })
    }

    fn face(&mut self, file: &PathBuf) -> Option<Arc<Face>> {
        self.faces
            .entry(file.clone())
            .or_insert_with(|| {
                let bytes: Arc<[u8]> = std::fs::read(file).ok()?.into();
                Face::new(bytes).map(Arc::new)
            })
            .clone()
    }
}

/// Ce qui fait l'image d'un calque : son texte, son style et sa place, et
/// le cadre — ni ses instants ni ses gestes, qui se jouent sur elle.
fn key(layer: &TextLayer, frame: (u32, u32)) -> String {
    let drawn = (
        layer.content(),
        &layer.style,
        layer.anchor,
        layer.position(),
        frame,
    );
    serde_json::to_string(&drawn).unwrap_or_default()
}

/// Le coin haut gauche du bloc de `size` pixels de `layer` dans un cadre
/// de `frame` pixels : `x=w*fx-text_w*ax`, tronqué à l'entier comme
/// `drawtext` le lit (`render/compile/text/place.rs`).
fn block(layer: &TextLayer, frame: (u32, u32), size: (f64, f64)) -> (f64, f64) {
    let (x, y) = layer.position();
    let (ax, ay) = anchored(layer.anchor);
    let at = |side: u32, fraction: svarog_timeline::Ratio, extent: f64, pull: f64| {
        #[expect(clippy::cast_precision_loss, reason = "une fraction d'affichage")]
        let fraction = fraction.num() as f64 / f64::from(fraction.den().get());
        (f64::from(side) * fraction - extent * pull).trunc()
    };
    (at(frame.0, x, size.0, ax), at(frame.1, y, size.1, ay))
}

/// Le point du bloc que l'ancre pose, en fraction de sa largeur et de sa
/// hauteur.
pub(crate) const fn anchored(anchor: Anchor) -> (f64, f64) {
    let x = match anchor {
        Anchor::TopLeft | Anchor::CenterLeft | Anchor::BottomLeft => 0.0,
        Anchor::TopCenter | Anchor::Center | Anchor::BottomCenter => 0.5,
        Anchor::TopRight | Anchor::CenterRight | Anchor::BottomRight => 1.0,
    };
    let y = match anchor {
        Anchor::TopLeft | Anchor::TopCenter | Anchor::TopRight => 0.0,
        Anchor::CenterLeft | Anchor::Center | Anchor::CenterRight => 0.5,
        Anchor::BottomLeft | Anchor::BottomCenter | Anchor::BottomRight => 1.0,
    };
    (x, y)
}
