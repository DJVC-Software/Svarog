//! L'incrustation et le masque d'un clip (SV-447) : ce qui rend une part
//! de son image transparente, pour que les pistes du dessous s'y voient.
//!
//! ```text
//! [v5]split[v6][v7];
//! [v7]format=pix_fmts=rgba,colorkey=color=0x00ff00:similarity=0.30:blend=0.10,
//!     alphaextract[v10];                          l'alpha, lu de la source
//! [v6]despill=type=green:mix=0.50[v11];             puis les effets (SV-446)
//! [v12][v10]alphamerge[v13];
//! [v13]format=pix_fmts=rgba,geq=…:a='alpha(X,Y)*(…)'[v15]   le masque
//! ```
//!
//! **L'incrustation lit l'image d'origine** : son alpha se calcule sur une
//! branche à part, puis rejoint l'image une fois ses effets posés. Un
//! look ou le noir et blanc ne changent donc pas ce qui part avec le
//! fond, et `vignette`, qui jette l'alpha (mesuré sur ffmpeg 9), ne le
//! perd pas.
//!
//! **`colorkey` plutôt que `chromakey`** : il compare en RVB, l'espace où
//! la couleur s'écrit et où la pipette la prend. La suppression du
//! débordement (`despill`) ne connaît que le vert et le bleu : elle suit
//! le plus fort des deux dans la couleur du fond, et ne s'applique pas à
//! un fond où le rouge domine.
//!
//! **Le masque multiplie l'alpha** par une expression de chaque pixel
//! (`geq`), dont le centre, la taille et le contour suivent leurs courbes
//! (`curve.rs`) à chaque trame : 1 au-dedans, 0 au-dehors, une pente sur
//! le contour adouci.

use svarog_timeline::{Key, Mask, Shape, Timecode};

use crate::graph::{FilterNode, VideoLabel};

use super::super::Builder;
use super::super::curve::{clock, curve};
use super::super::grade::hundredths;

impl Builder<'_> {
    /// `[label]` en deux branches : l'image, son débordement ôté, et
    /// l'alpha que `key` en garde.
    pub(super) fn keyed(&mut self, label: VideoLabel, key: Key) -> (VideoLabel, VideoLabel) {
        let [kept, keyed] = [(); 2].map(|()| self.labels.video());
        self.graph.nodes.push(FilterNode::new(
            "split",
            Vec::<(String, String)>::new(),
            [label.into()],
            [kept.into(), keyed.into()],
        ));
        let color = key.color;
        let rgba = self.video_node("format", [("pix_fmts", "rgba")], keyed);
        let args = [
            (
                "color",
                format!("0x{:02x}{:02x}{:02x}", color.r, color.g, color.b),
            ),
            ("similarity", hundredths(key.tolerance.value().max(1))),
            ("blend", hundredths(key.softness.value())),
        ];
        let cut = self.video_node("colorkey", args, rgba);
        let alpha = self.video_node("alphaextract", Vec::<(&str, &str)>::new(), cut);
        let screen = if color.g >= color.b { "green" } else { "blue" };
        let spilled = key.spill.value() > 0 && color.r < color.g.max(color.b);
        let image = if spilled {
            let args = [
                ("type", screen.to_owned()),
                ("mix", hundredths(key.spill.value())),
            ];
            self.video_node("despill", args, kept)
        } else {
            kept
        };
        (image, alpha)
    }

    /// `image` qui prend l'alpha `alpha`.
    pub(super) fn merged(&mut self, image: VideoLabel, alpha: VideoLabel) -> VideoLabel {
        let out = self.labels.video();
        self.graph.nodes.push(FilterNode::new(
            "alphamerge",
            Vec::<(String, String)>::new(),
            [image.into(), alpha.into()],
            [out.into()],
        ));
        out
    }

    /// `[label]` transparent hors de `mask` ; la branche commence à
    /// `origin` dans le clip.
    pub(super) fn masked(
        &mut self,
        label: VideoLabel,
        mask: &Mask,
        origin: Timecode,
    ) -> VideoLabel {
        let rgba = self.video_node("format", [("pix_fmts", "rgba")], label);
        let inside = coverage(mask, origin);
        let args = [
            ("r", "r(X,Y)".to_owned()),
            ("g", "g(X,Y)".to_owned()),
            ("b", "b(X,Y)".to_owned()),
            ("a", format!("alpha(X,Y)*({inside})")),
        ];
        let out = self.video_node("geq", args, rgba);
        self.video_node("format", [("pix_fmts", "rgba")], out)
    }
}

/// La part de chaque pixel que `mask` garde, de 0 à 1, en expression de
/// `X`, `Y`, `W`, `H` et du temps `T`.
fn coverage(mask: &Mask, origin: Timecode) -> String {
    let now = clock("T", origin);
    let [x, y, width, height, feather] = mask.shares().map(|share| curve(share, &now));
    // Le centre d'un pixel, et la demi-taille jamais nulle : une division
    // par zéro rendrait l'expression indéfinie.
    let u = format!("(X+0.5-W*({x})/100)/max(W*({width})/200,0.5)");
    let v = format!("(Y+0.5-H*({y})/100)/max(H*({height})/200,0.5)");
    let distance = match mask.shape {
        Shape::Ellipse => format!("hypot({u},{v})"),
        Shape::Rectangle => format!("max(abs({u}),abs({v}))"),
    };
    let edge = format!("clip((1-{distance})/max(({feather})/100,0.001),0,1)");
    if mask.invert {
        format!("1-{edge}")
    } else {
        edge
    }
}
