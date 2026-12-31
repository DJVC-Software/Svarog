//! Le fond aux coins arrondis et son contour (SV-427) : ce que `drawtext`
//! ne dessine pas, posé sous le texte.
//!
//! ```text
//! [v3]split[v4][v5];[v5]trim=start=2:end=4,format=yuva420p
//! ,drawbox=…:c=black@0:replace=1
//! ,drawtext=…:fontcolor=0x00000000:box=1:boxcolor=…:boxborderw=40[v6]
//! ;[v6]split[v7][v8];[v8]alphaextract,split[v9][v10]
//! ;[v10]crop=57:57:0:0,geq=lum=…[v11];[v9][v11]morpho=mode=open…[v12]
//! ;[v7][v12]alphamerge[v13];[v4][v13]overlay=eof_action=pass:repeatlast=0[v14]
//! ```
//!
//! **Le fond se dessine seul sur une toile transparente**, le `drawtext`
//! du texte aux glyphes transparents, avec ses gestes : il a la taille et
//! la place exactes du bloc à chaque trame, pop et glissement compris.
//! Ses coins s'arrondissent par une **ouverture morphologique** de son
//! masque par un disque du rayon voulu (`morpho`, mesuré sur ffmpeg 9) :
//! éroder puis dilater par un disque rend un rectangle aux coins de ce
//! rayon exactement, et laisse ses côtés en place.
//!
//! **La branche du fond est coupée à la fenêtre du calque** (`trim`) :
//! mesuré sur ffmpeg 9, une vidéo 1080 × 1920 de 10 s avec un bandeau de
//! 2 s se rend en 4,8 s au lieu de 7,7 s quand la branche court toute la
//! vidéo (1,8 s pour un fond droit). Hors de la fenêtre, `overlay`
//! (`eof_action=pass`, `repeatlast=0`) laisse passer l'image telle quelle.
//!
//! **Le contour est au bord intérieur du fond**, comme un rectangle
//! arrondi tracé avec un trait : le fond garde la taille que sa marge lui
//! donne, le contour en prend l'épaisseur, et la couleur du fond, en
//! retrait d'autant, garde des coins concentriques.

use svarog_timeline::{Rgba, TextStyle};

use crate::graph::{FilterNode, VideoLabel};

use super::super::Builder;
use super::style::color;

/// Les options d'un `drawtext`, dans l'ordre d'écriture.
pub(super) type Options = Vec<(String, String)>;

/// Un fond à poser : sa couleur, sa marge autour du texte et son rayon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rounded {
    /// Sa couleur.
    pub color: Rgba,
    /// Sa marge autour du bloc, en pixels.
    pub padding: u16,
    /// Le rayon de ses coins, en pixels.
    pub radius: u16,
}

/// Les fonds de `style`, du dessous au dessus ; aucun quand `drawtext`
/// suffit — pas de fond, ou un fond droit sans contour.
pub(super) fn rounded(style: &TextStyle) -> Vec<Rounded> {
    let finish = style.finish;
    let Some(background) = style.background else {
        return Vec::new();
    };
    if finish.box_radius_px == 0 && finish.box_outline.is_none() {
        return Vec::new();
    }
    let (padding, radius) = (finish.box_padding_px, finish.box_radius_px);
    let fill = |inset: u16| Rounded {
        color: background,
        padding: padding.saturating_sub(inset),
        radius: radius.saturating_sub(inset),
    };
    match finish.box_outline {
        None => vec![fill(0)],
        Some(outline) => vec![
            Rounded {
                color: outline.color,
                padding,
                radius,
            },
            fill(outline.width_px),
        ],
    }
}

impl Builder<'_> {
    /// Pose sur `from` le fond `boxed`, que dessinent les `drawtext`
    /// d'options `drawn` (celles du texte, ses glyphes à rendre
    /// transparents ; une par image d'un geste qui change le corps,
    /// `frames.rs`), la branche coupée à la fenêtre `(start, end)` où le
    /// calque se montre ; écrit `to`.
    pub(super) fn rounded_box(
        &mut self,
        (from, to): (VideoLabel, VideoLabel),
        boxed: Rounded,
        (drawn, (start, end)): (Vec<Options>, (&str, &str)),
    ) {
        let [kept, base, cut] = [(); 3].map(|()| self.labels.video());
        self.node("split", Vec::new(), (&[from], &[kept, base]));
        let window = vec![pair("start", start), pair("end", end)];
        self.node("trim", window, (&[base], &[cut]));
        let ghosts = drawn.into_iter().map(|one| boxed_options(one, boxed));
        let painted = self.painted(cut, ghosts.collect());
        let shaped = if boxed.radius == 0 {
            painted
        } else {
            let [alpha, mask, rounded] = [(); 3].map(|()| self.labels.video());
            self.node("split", Vec::new(), (&[painted], &[alpha, mask]));
            let opened = self.opened(mask, boxed.radius);
            self.node("alphamerge", Vec::new(), (&[alpha, opened], &[rounded]));
            rounded
        };
        let laid = vec![pair("eof_action", "pass"), pair("repeatlast", "0")];
        self.node("overlay", laid, (&[kept, shaped], &[to]));
    }

    /// Le fond seul, que les `drawtext` d'options `options` dessinent l'un
    /// après l'autre sur une toile transparente de la taille de `base`.
    pub(super) fn painted(&mut self, base: VideoLabel, options: Vec<Options>) -> VideoLabel {
        let [canvas, blanked] = [(); 2].map(|()| self.labels.video());
        let format = vec![pair("pix_fmts", "yuva420p")];
        self.node("format", format, (&[base], &[canvas]));
        let blank = vec![
            pair("w", "iw"),
            pair("h", "ih"),
            pair("c", "black@0"),
            pair("t", "fill"),
            pair("replace", "1"),
        ];
        self.node("drawbox", blank, (&[canvas], &[blanked]));
        let mut painted = blanked;
        for one in options {
            let next = self.labels.video();
            self.node("drawtext", one, (&[painted], &[next]));
            painted = next;
        }
        painted
    }

    /// Le masque de l'image `painted` ouvert par un disque de `radius`
    /// pixels.
    fn opened(&mut self, painted: VideoLabel, radius: u16) -> VideoLabel {
        let [extracted, whole, cut, disc, opened] = [(); 5].map(|()| self.labels.video());
        self.node("alphaextract", Vec::new(), (&[painted], &[extracted]));
        self.node("split", Vec::new(), (&[extracted], &[whole, cut]));
        let side = (u32::from(radius) * 2 + 1).to_string();
        let crop = vec![
            pair("w", &side),
            pair("h", &side),
            pair("x", "0"),
            pair("y", "0"),
        ];
        let cropped = self.labels.video();
        self.node("crop", crop, (&[cut], &[cropped]));
        let round = format!("255*lte(hypot(X-{radius},Y-{radius}),{radius})");
        self.node("geq", vec![pair("lum", &round)], (&[cropped], &[disc]));
        let open = vec![pair("mode", "open"), pair("structure", "first")];
        self.node("morpho", open, (&[whole, disc], &[opened]));
        opened
    }

    /// Un nœud `name` d'options `options`, de `inputs` vers `outputs`.
    pub(super) fn node(
        &mut self,
        name: &str,
        options: Vec<(String, String)>,
        (inputs, outputs): (&[VideoLabel], &[VideoLabel]),
    ) {
        self.graph.nodes.push(FilterNode::new(
            name,
            options,
            inputs.iter().map(|label| (*label).into()),
            outputs.iter().map(|label| (*label).into()),
        ));
    }
}

/// Les options du texte `drawn`, glyphes transparents, et le fond `boxed`.
fn boxed_options(drawn: Vec<(String, String)>, boxed: Rounded) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> = drawn
        .into_iter()
        .map(|(name, value)| match name.as_str() {
            "fontcolor" => (name, "0x00000000".to_owned()),
            _ => (name, value),
        })
        .collect();
    options.push(pair("box", "1"));
    options.push(pair("boxcolor", &color(boxed.color)));
    options.push(pair("boxborderw", &boxed.padding.to_string()));
    options
}

/// Une option, nom et valeur.
pub(super) fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

#[cfg(test)]
mod tests;
