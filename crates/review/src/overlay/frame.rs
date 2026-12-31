//! Les titres d'une image de la lecture (SV-470) : lesquels, dans quel
//! ordre, et ce que leurs gestes font à cet instant.
//!
//! **Les mêmes que le rendu** (`render/compile/text/stack.rs`) : les pistes
//! texte non muettes, de la plus basse à la plus haute, et dans chacune les
//! calques par début ; le dernier se pose par-dessus. Un calque se montre
//! sur `[début, fin)`.
//!
//! **Ce que le serveur garde dans l'image** ne se dessine pas une seconde
//! fois : les calques qu'il dit avoir rendus (`skipped`), et ceux à la
//! machine à écrire, par la même règle que lui.
//!
//! **Le texte qu'on tape** remplace celui du calque dès la frappe : la
//! fenêtre n'attend pas qu'il parte.

use std::sync::Arc;

use svarog_render::{Moment, moment};
use svarog_timeline::{AnimationKind, TextLayer, Timecode, TrackKind};

use super::{Overlay, Sprite};
use crate::domain::{ItemId, Scene};

/// Ce que la fenêtre montre : la scène, l'instant de l'image, les calques
/// que le serveur a rendus, et le texte en cours de frappe.
pub(crate) struct Shown<'a> {
    pub(crate) scene: &'a Scene,
    pub(crate) at: Timecode,
    pub(crate) skipped: &'a [String],
    pub(crate) draft: Option<(&'a ItemId, &'a str)>,
}

/// Un titre à poser : son image, sa clé, ses gestes à l'instant, et le
/// point de son ancre dans le cadre, autour duquel il grandit.
#[derive(Debug, Clone)]
pub(crate) struct Drawn {
    pub(crate) key: String,
    pub(crate) sprite: Arc<Sprite>,
    pub(crate) moment: Moment,
    pub(crate) anchor: (f64, f64),
}

/// Les titres de `shown`, du dessous au dessus, peints par `overlay`.
pub(crate) fn drawn_at(overlay: &mut Overlay, shown: &Shown<'_>) -> Vec<Drawn> {
    let resolution = shown.scene.facts().resolution;
    let frame = (resolution.width, resolution.height);
    let lanes = shown.scene.lanes().iter();
    let texts = lanes.filter(|lane| lane.kind == TrackKind::Text && !lane.muted);
    let mut drawn = Vec::new();
    for block in texts.flat_map(|lane| lane.layers.items()) {
        if !block.span.contains(shown.at) || shown.skipped.contains(&block.id.0) {
            continue;
        }
        let Some(layer) = block
            .title
            .as_ref()
            .and_then(|title| title.layer.as_deref())
        else {
            continue;
        };
        if typed(layer) {
            continue;
        }
        let layer = drafted(layer, &block.id, shown.draft);
        if let Some((key, sprite)) = overlay.sprite(&layer, frame) {
            drawn.push(Drawn {
                key,
                sprite,
                moment: gestures(&layer, shown.at),
                anchor: anchor(&layer, frame),
            });
        }
    }
    drawn
}

/// Vrai si `layer` entre ou sort à la machine à écrire : le serveur le
/// garde dans son image (`mcp/…/play/letters.rs`).
pub(crate) fn typed(layer: &TextLayer) -> bool {
    let motion = layer.motion;
    [motion.entrance, motion.exit]
        .into_iter()
        .flatten()
        .any(|animation| animation.kind == AnimationKind::Typewriter)
}

/// `layer`, son texte remplacé par `draft` s'il est le calque qu'on tape.
fn drafted(layer: &TextLayer, id: &ItemId, draft: Option<(&ItemId, &str)>) -> TextLayer {
    let mut drawn = layer.clone();
    if let Some((_, text)) = draft.filter(|(typed, _)| *typed == id) {
        // Un texte vide ne s'écrit pas : le calque garde le sien.
        let _ = drawn.set_content(text);
    }
    drawn
}

/// Les gestes de `layer` à l'instant `at`.
fn gestures(layer: &TextLayer, at: Timecode) -> Moment {
    let seconds = |time: Option<Timecode>| {
        time.map_or(0.0, |time| {
            #[expect(clippy::cast_precision_loss, reason = "un instant d'affichage")]
            let value = time.num() as f64 / f64::from(time.den().get());
            value
        })
    };
    let since = seconds(at.checked_sub(layer.range.start()).ok());
    let until = seconds(layer.range.end().checked_sub(at).ok());
    moment(layer, since, until)
}

/// Le point de l'ancre de `layer` dans un cadre de `frame` pixels.
fn anchor(layer: &TextLayer, frame: (u32, u32)) -> (f64, f64) {
    let (x, y) = layer.position();
    let fraction = |ratio: svarog_timeline::Ratio| {
        #[expect(clippy::cast_precision_loss, reason = "une fraction d'affichage")]
        let value = ratio.num() as f64 / f64::from(ratio.den().get());
        value
    };
    (
        f64::from(frame.0) * fraction(x),
        f64::from(frame.1) * fraction(y),
    )
}
