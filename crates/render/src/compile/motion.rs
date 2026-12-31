//! L'image d'un clip dont la transformation varie dans le temps (SV-422).
//!
//! Un clip sans image clé garde la chaîne de `image.rs`, octet pour octet.
//! Un clip animé prend une chaîne dont chaque filtre relit son réglage à
//! chaque trame :
//!
//! ```text
//! [v6]format=pix_fmts=rgba[v7];
//! [v7]geq=r=r(X,Y):g=g(X,Y):b=b(X,Y):a=alpha(X,Y)*O*Cg*Cd*Ch*Cb[v8];  opacité, recadrage
//! [v8]rotate=a=(R)*PI/180:ow=hypot(iw,ih):oh=ow:c=none[v9];          rotation
//! [v9]scale=w=iw*(S)/100:h=ih*(S)/100:eval=frame[v10];               échelle
//! color=…[v11];[v11][v10]overlay=x=(W-w)/2+(X):y=(H-h)/2+(Y):…[v12]
//! ```
//!
//! **Pourquoi pas les filtres de la chaîne fixe.** `colorchannelmixer` et
//! `drawbox` ne relisent pas une expression du temps à chaque trame :
//! `geq` le fait, et calcule l'alpha d'un coup — opacité et bords
//! recadrés multipliés. `rotate` sort un cadre de taille fixe, choisie à
//! l'ouverture du filtre : celui de l'image tournée d'un quart de tour au
//! pire (`hypot`), pour que toute rotation y tienne. L'échelle vient donc
//! **après** la rotation : la taille de l'image change d'une trame à
//! l'autre (`eval=frame`), et seul `overlay`, qui relit les dimensions de
//! chaque trame, la suit. Une échelle et une rotation uniformes
//! commutent : l'image est la même que dans l'ordre de la chaîne fixe.
//!
//! Un membre fixe à sa valeur neutre n'ajoute rien, comme dans la chaîne
//! fixe ; un membre fixe ailleurs s'y écrit comme une constante.

use svarog_timeline::{Animated, Timecode, Transform};

use crate::graph::VideoLabel;

use super::Builder;
use super::curve::{clock, curve};

impl Builder<'_> {
    /// `[label]`, à la cadence de la timeline, l'image transformée comme
    /// `transform` le dit à chaque trame ; la branche commence à `origin`
    /// dans le clip.
    pub(super) fn animated(
        &mut self,
        label: VideoLabel,
        transform: &Transform,
        origin: Timecode,
    ) -> VideoLabel {
        let mut layer = self.video_node("format", [("pix_fmts", "rgba")], label);
        if let Some(alpha) = alpha(transform, &clock("T", origin)) {
            let args = [
                ("r", "r(X,Y)".to_owned()),
                ("g", "g(X,Y)".to_owned()),
                ("b", "b(X,Y)".to_owned()),
                ("a", alpha),
            ];
            layer = self.video_node("geq", args, layer);
        }
        let now = clock("t", origin);
        if !is_fixed_at(&transform.rotation, 0) {
            let angle = format!("({})*PI/180", curve(&transform.rotation, &now));
            let args = [
                ("a", angle),
                ("ow", "hypot(iw,ih)".to_owned()),
                ("oh", "ow".to_owned()),
                ("c", "none".to_owned()),
            ];
            layer = self.video_node("rotate", args, layer);
        }
        if !is_fixed_at(&transform.scale, 100) {
            let scale = curve(&transform.scale, &now);
            let args = [
                ("w", format!("iw*({scale})/100")),
                ("h", format!("ih*({scale})/100")),
                ("eval", "frame".to_owned()),
            ];
            layer = self.video_node("scale", args, layer);
        }
        let x = format!("+({})", curve(&transform.x, &now));
        let y = format!("+({})", curve(&transform.y, &now));
        self.placed(layer, [&x, &y])
    }
}

/// Vrai si `animated` vaut `neutral` tout le long du clip.
fn is_fixed_at<const MIN: i32, const MAX: i32>(
    animated: &Animated<MIN, MAX>,
    neutral: i32,
) -> bool {
    animated
        .fixed()
        .is_some_and(|level| level.value() == neutral)
}

/// L'alpha de chaque pixel, à l'instant `now` du clip : l'opacité, puis
/// un facteur nul hors de chaque bord recadré ; `None` si rien ne le
/// change.
fn alpha(transform: &Transform, now: &str) -> Option<String> {
    let edges = [
        (&transform.crop_top, "gte(Y,H*({})/100)"),
        (&transform.crop_bottom, "lt(Y,H*(100-({}))/100)"),
        (&transform.crop_left, "gte(X,W*({})/100)"),
        (&transform.crop_right, "lt(X,W*(100-({}))/100)"),
    ];
    let mut factors = Vec::new();
    if !is_fixed_at(&transform.opacity, 100) {
        factors.push(format!("({})/100", curve(&transform.opacity, now)));
    }
    for (share, mask) in edges {
        if !is_fixed_at(share, 0) {
            factors.push(mask.replace("{}", &curve(share, now)));
        }
    }
    if factors.is_empty() {
        return None;
    }
    Some(format!("alpha(X,Y)*{}", factors.join("*")))
}
