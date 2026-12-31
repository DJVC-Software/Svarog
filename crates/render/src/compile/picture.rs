//! Les effets de l'image d'un clip (SV-446), posés après sa correction de
//! couleur (`grade.rs`) et **avant** le `pad` ou le fond d'un clip
//! transformé : les bandes noires ne se voilent ni ne prennent de grain.
//!
//! ```text
//! [v5]lut3d=file=…/look.cube:interp=trilinear[v6];     LUT à 100 %
//! [v6]hue=s=0.40[v7];                                  noir et blanc 60
//! [v7]gblur=sigma=6.00[v8];                            flou 30, cadre de 1080
//! [v8]unsharp=lx=5:ly=5:la=0.75[v9];                   netteté 50
//! [v9]vignette=angle=40*PI/200:eval=frame[v10];        vignette 40
//! [v10]format=pix_fmts=yuva444p[v11];[v11]noise=c0s=6:c0f=t[v12]   grain 20
//! ```
//!
//! **L'ordre est celui d'un étalonnage** : le look d'abord, qui fixe les
//! couleurs, puis ce qui les retire, puis ce qui travaille les contours,
//! et le grain en dernier, qu'aucun flou ne doit lisser.
//!
//! **Un effet animé** (SV-422) suit sa courbe à chaque trame. La vignette
//! et le noir et blanc relisent une expression du temps (`curve.rs`) ;
//! `gblur`, `unsharp`, `noise` et `lut3d` ne le savent pas : l'effet est
//! rendu à sa force la plus haute, puis mêlé à l'image d'origine dans la
//! part que la courbe donne (`mix.rs`). Netteté, grain et LUT sont
//! linéaires dans leur force : le mélange est l'effet à cette force. Le
//! flou ne l'est pas : à mi-chemin, c'est un fondu entre net et flou.
//!
//! **La LUT s'interpole en trilinéaire**, non en tétraédrique : mesuré
//! sur ffmpeg 9, une LUT identité laisse chaque pixel d'une mire RGB tel
//! quel en trilinéaire, quand le tétraédrique en déplace d'une unité par
//! ses arrondis (`tests/clip_picture.rs`).
//!
//! **L'incrustation et le masque** (SV-447, `cutout.rs`) encadrent la
//! chaîne : l'alpha du fond se lit avant les effets, et le masque
//! s'applique après eux.
//!
//! **Les forces se traduisent sur le cadre de la timeline**, non en
//! pixels fixes : le rayon du flou suit la hauteur, et l'aperçu réduit
//! du moniteur montre le même flou que l'export.

use svarog_timeline::{Amount, Lut, Timecode, VideoEffects};

use crate::graph::VideoLabel;

use super::Builder;
use super::curve::{clock, curve};
use super::grade::hundredths;

mod cutout;
mod mix;

/// Un effet que ffmpeg ne sait pas animer.
#[derive(Clone, Copy)]
enum Fixed<'a> {
    Blur,
    Sharpen,
    Grain,
    /// La LUT de ce fichier, sans force : celle-ci se mêle à part.
    Lut(&'a str),
}

impl Builder<'_> {
    /// `[label]` passé par `effects`, ou tel quel s'ils sont neutres ; la
    /// branche commence à `origin` dans le clip.
    pub(super) fn effected(
        &mut self,
        label: VideoLabel,
        effects: &VideoEffects,
        origin: Timecode,
    ) -> VideoLabel {
        let (mut out, alpha) = match effects.key {
            Some(key) => {
                let (image, alpha) = self.keyed(label, key);
                (image, Some(alpha))
            }
            None => (label, None),
        };
        if let Some(lut) = &effects.lut {
            out = self.looked(out, lut, origin);
        }
        let now = clock("t", origin);
        if !is_off(&effects.monochrome) {
            let saturation = match effects.monochrome.fixed() {
                Some(level) => hundredths(100 - level.value()),
                None => format!("1-({})/100", curve(&effects.monochrome, &now)),
            };
            out = self.video_node("hue", [("s", saturation)], out);
        }
        out = self.amounted(out, Fixed::Blur, (&effects.blur, origin));
        out = self.amounted(out, Fixed::Sharpen, (&effects.sharpen, origin));
        if !is_off(&effects.vignette) {
            let angle = format!("({})*PI/200", curve(&effects.vignette, &now));
            let args = [("angle", angle), ("eval", "frame".to_owned())];
            out = self.video_node("vignette", args, out);
        }
        out = self.amounted(out, Fixed::Grain, (&effects.grain, origin));
        if let Some(alpha) = alpha {
            out = self.merged(out, alpha);
        }
        match &effects.mask {
            Some(mask) => self.masked(out, mask, origin),
            None => out,
        }
    }

    /// `[label]` passé par la LUT `lut` à sa force.
    fn looked(&mut self, label: VideoLabel, lut: &Lut, origin: Timecode) -> VideoLabel {
        let effect = Fixed::Lut(&lut.path);
        if lut
            .strength
            .fixed()
            .is_some_and(|level| level.value() == 100)
        {
            return self.fixed(label, effect, 100);
        }
        self.mixed(label, (effect, 100), (&lut.strength, origin))
    }

    /// `[label]` passé par `effect` à la force `amount`, fixe ou animée.
    fn amounted(
        &mut self,
        label: VideoLabel,
        effect: Fixed<'_>,
        (amount, origin): (&Amount, Timecode),
    ) -> VideoLabel {
        if let Some(level) = amount.fixed() {
            if level.value() == 0 {
                return label;
            }
            return self.fixed(label, effect, level.value());
        }
        let top = amount
            .keys()
            .iter()
            .map(|key| key.value.value())
            .max()
            .unwrap_or_default();
        if top == 0 {
            return label;
        }
        self.mixed(label, (effect, top), (amount, origin))
    }

    /// `[label]` passé par `effect` à la force `level`, de 1 à 100.
    fn fixed(&mut self, label: VideoLabel, effect: Fixed<'_>, level: i32) -> VideoLabel {
        match effect {
            Fixed::Blur => {
                let height = i64::from(self.settings.resolution().1);
                let sigma = i64::from(level) * height / 54;
                let sigma = i32::try_from(sigma).unwrap_or(i32::MAX);
                self.video_node("gblur", [("sigma", hundredths(sigma))], label)
            }
            Fixed::Sharpen => {
                let amount = hundredths(level * 3 / 2);
                let args = [
                    ("lx", "5".to_owned()),
                    ("ly", "5".to_owned()),
                    ("la", amount),
                ];
                self.video_node("unsharp", args, label)
            }
            Fixed::Grain => {
                // Sur la seule luminance : un grain sur la chrominance se
                // verrait en points de couleur, ce que la pellicule n'a pas.
                let planar = self.video_node("format", [("pix_fmts", "yuva444p")], label);
                let strength = ((level * 3 + 5) / 10).max(1).to_string();
                let args = [("c0s", strength), ("c0f", "t".to_owned())];
                self.video_node("noise", args, planar)
            }
            Fixed::Lut(path) => {
                let args = [("file", path), ("interp", "trilinear")];
                self.video_node("lut3d", args, label)
            }
        }
    }
}

/// Vrai pour une force nulle tout le long.
fn is_off(amount: &Amount) -> bool {
    amount.fixed().is_some_and(|level| level.value() == 0)
}
