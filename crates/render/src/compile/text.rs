//! Un calque texte devient un `drawtext` posé sur l'image montée.
//!
//! ```text
//! [v12]drawtext=text=Titre:expansion=none:fontfile=…/DejaVuSans.ttf:fontsize=48
//! :fontcolor=0xffffffff:text_align=center:x=w*1/2-text_w/2:y=h*1/2-text_h/2
//! :enable=gte(t\,0)*lt(t\,2)[v13]
//! ```
//!
//! Après `concat`, comme les sous-titres (`subtitles.rs`) : un calque se
//! pose sur la timeline montée, à ses instants à elle. Un nœud par
//! calque, dans l'ordre d'empilement (`stack.rs`) — le dernier dessine
//! par-dessus.
//!
//! **Le texte ne s'expanse pas.** `drawtext` lit par défaut `%{…}` comme
//! une fonction dans `text=` : mesuré sur ffmpeg 9.0.1, un titre portant
//! `100%{pts}` dessine l'horodatage de la trame à la place du texte, et
//! un `%` seul arrête le rendu en cours de route (« Stray % near … », à
//! la demande de trame, pas au lancement). `expansion=none` rend au texte
//! sa lettre : le calque porte celui de l'auteur, jamais une
//! expression. Les deux niveaux d'échappement du graphe
//! (`graph/escape.rs`) suffisent alors — vérifié trame contre trame
//! entre `text=` et un `textfile=` des mêmes octets : apostrophe,
//! deux-points, virgule, crochets, point-virgule, antislash, `%` et
//! saut de ligne donnent la même image.
//!
//! **Un calque gras sans fichier gras se pose en deux passes** quand il a
//! un contour (`pass.rs`, SV-423) : deux nœuds, le second sur le premier.
//!
//! **La visibilité est un intervalle demi-ouvert**, comme la [`TimeRange`]
//! du calque : `gte(t,S)*lt(t,E)` et non `between(t,S,E)`. Mesuré : avec
//! `between`, deux calques voisins — l'un jusqu'à 2 s, l'autre à partir
//! de 2 s — se dessinent tous deux sur la trame de 2 s.

use svarog_timeline::{Shadow, TextLayer};

use crate::domain::Error;
use crate::graph::{FilterNode, VideoLabel};

use super::Builder;
use super::time::seconds;

use self::frames::{Draw, Timing, draws};
pub use self::moment::{Moment, moment};
use self::motion::{Clock, Moving, moving};
pub use self::pass::Pass;
use self::place::place;
pub use self::plan::{TextPlan, text_plan};
use self::rounded::Options;
pub use self::rounded::Rounded;
pub(super) use self::stack::{Shown, layers};
use self::style::{aligned, color, decorations};
use self::typed::{Piece, pieces};

mod dress;
mod frames;
mod moment;
mod motion;
mod pass;
mod place;
mod plan;
mod rounded;
mod shade;
mod stack;
mod style;
mod typed;

impl Builder<'_> {
    /// Pose le calque de `shown` sur `image` et écrit `out`, aux
    /// instants que la fenêtre du rendu lui a donnés (`stack.rs`).
    ///
    /// # Errors
    ///
    /// [`Error::FontNotFound`] si l'index des polices ne connaît pas
    /// celle que le style du calque nomme ; [`Error::TimeOverflow`] si
    /// les bornes de visibilité ne s'écrivent pas en microsecondes.
    pub(super) fn text_layer(
        &mut self,
        shown: &Shown<'_>,
        image: VideoLabel,
        out: VideoLabel,
    ) -> Result<(), Error> {
        let plan = text_plan(shown.layer, self.assets.fonts)?;
        // Le texte du graphe est de l'UTF-8 : un chemin qui ne s'y écrit
        // pas ne peut pas nommer la police de ce calque.
        let file = plan.font.to_str().ok_or(Error::FontNotFound {
            layer: shown.layer.id,
        })?;
        let clock = Clock {
            start: seconds(shown.own.start())?,
            end: seconds(shown.own.end())?,
        };
        let drawing = Drawing {
            layer: &plan.layer,
            file,
            passes: &plan.passes,
            boxes: &plan.boxes,
            soft: plan.soft,
            window: (
                seconds(shown.visible.start())?,
                seconds(shown.visible.end())?,
            ),
        };
        let timing = Timing {
            clock: &clock,
            own: shown.own,
            rate: self.settings.frame_rate(),
        };
        let pieces = pieces(&plan.layer, shown.own, shown.visible)?;
        let groups = draws(&plan.layer, pieces, &moving(&plan.layer, &clock), &timing)?;
        let shaded = drawing.boxes.len() + usize::from(plan.soft.is_some());
        let passes = drawing.passes.len();
        let mut chain = Chain {
            from: image,
            out,
            left: groups
                .iter()
                .map(|draws| shaded + draws.len() * passes)
                .sum(),
        };
        for draws in &groups {
            self.piece(&drawing, draws, &mut chain);
        }
        Ok(())
    }

    /// Les fonds arrondis puis les passes d'un morceau, nœud après nœud
    /// de `draws`, à la suite de `chain`.
    ///
    /// Un fond ou une ombre reste **une** branche par morceau, ses nœuds
    /// dessinés l'un après l'autre sur sa toile (`frames.rs`).
    fn piece(&mut self, drawing: &Drawing<'_>, draws: &[Draw], chain: &mut Chain) {
        let ghost = Face {
            file: drawing.file,
            pass: Pass {
                stroke: None,
                dressed: false,
            },
        };
        for boxed in drawing.boxes {
            let link = chain.next(self);
            let options = every(drawing.layer, ghost, draws);
            let (start, end) = &drawing.window;
            self.rounded_box(link, *boxed, (options, (start, end)));
        }
        self.soft_piece(drawing, draws, chain);
        for pass in drawing.passes {
            let face = Face {
                file: drawing.file,
                pass: *pass,
            };
            for options in every(drawing.layer, face, draws) {
                let (from, to) = chain.next(self);
                let node = FilterNode::new("drawtext", options, [from.into()], [to.into()]);
                self.graph.nodes.push(node);
            }
        }
    }

    /// L'ombre douce d'un morceau, s'il en a une : la silhouette de la
    /// première passe, contour compris, de chaque nœud de `draws`, à la
    /// suite de `chain`.
    fn soft_piece(&mut self, drawing: &Drawing<'_>, draws: &[Draw], chain: &mut Chain) {
        let (Some(shadow), Some(pass)) = (drawing.soft, drawing.passes.first()) else {
            return;
        };
        let link = chain.next(self);
        let face = Face {
            file: drawing.file,
            pass: Pass {
                stroke: pass.stroke,
                dressed: false,
            },
        };
        let options = every(drawing.layer, face, draws);
        let (start, end) = &drawing.window;
        self.soft_shadow(link, shadow, (options, (start, end)));
    }
}

/// Ce qui dessine un calque, morceau après morceau : le calque tel qu'il
/// se dessine, sa police, ses passes et ses fonds arrondis.
struct Drawing<'a> {
    layer: &'a TextLayer,
    file: &'a str,
    passes: &'a [Pass],
    boxes: &'a [Rounded],
    /// L'ombre douce, posée à part sous le texte (SV-478).
    soft: Option<Shadow>,
    /// Les bornes où il se montre dans le flux rendu, en secondes écrites.
    window: (String, String),
}

/// Les nœuds d'un calque, enchaînés : l'image d'où part le suivant, celle
/// où écrit le dernier, et combien il en reste.
struct Chain {
    from: VideoLabel,
    out: VideoLabel,
    left: usize,
}

impl Chain {
    /// L'entrée et la sortie du nœud suivant : `out` pour le dernier.
    fn next(&mut self, builder: &mut Builder<'_>) -> (VideoLabel, VideoLabel) {
        self.left = self.left.saturating_sub(1);
        let to = if self.left == 0 {
            self.out
        } else {
            builder.labels.video()
        };
        let from = std::mem::replace(&mut self.from, to);
        (from, to)
    }
}

/// Une passe et le fichier de police qu'elle ouvre.
#[derive(Clone, Copy)]
struct Face<'a> {
    file: &'a str,
    pass: Pass,
}

/// Les options de `face` pour chaque nœud de `draws`, dans l'ordre.
fn every(layer: &TextLayer, face: Face<'_>, draws: &[Draw]) -> Vec<Options> {
    draws
        .iter()
        .map(|draw| options(layer, face, &draw.piece, &draw.moving))
        .collect()
}

/// Les options du filtre, dans l'ordre d'écriture : le texte et ce qui le
/// dessine, puis où et quand — l'`enable` du morceau étant aux instants
/// du flux rendu, jamais à ceux que le calque porte (`stack.rs`) ; les
/// gestes animés en dernier, et seulement s'il y en a (SV-427).
fn options(
    layer: &TextLayer,
    face: Face<'_>,
    piece: &Piece,
    moving: &Moving,
) -> Vec<(String, String)> {
    let (style, file) = (&layer.style, face.file);
    let (x, y) = place(layer);
    let size = moving.scale.as_ref().map_or_else(
        || style.size_px.to_string(),
        |scale| format!("{}*{scale}", style.size_px),
    );
    let mut options = vec![
        ("text".to_owned(), piece.text.clone()),
        ("expansion".to_owned(), "none".to_owned()),
        ("fontfile".to_owned(), file.to_owned()),
        ("fontsize".to_owned(), size),
        ("fontcolor".to_owned(), color(style.color)),
        ("text_align".to_owned(), aligned(style.align).to_owned()),
    ];
    options.extend(decorations(style, face.pass));
    let shifted = |at: String, by: &Option<String>| {
        by.as_ref()
            .map_or_else(|| at.clone(), |by| format!("{at}+{by}"))
    };
    options.push(("x".to_owned(), shifted(x, &moving.dx)));
    options.push(("y".to_owned(), shifted(y, &moving.dy)));
    options.push(("enable".to_owned(), piece.enable.clone()));
    if let Some(alpha) = &moving.alpha {
        options.push(("alpha".to_owned(), alpha.clone()));
    }
    options
}

#[cfg(test)]
mod tests;
