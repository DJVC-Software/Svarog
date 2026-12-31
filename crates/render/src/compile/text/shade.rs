//! L'ombre douce d'un titre (SV-478) : ce que `drawtext` ne dessine pas,
//! posé sous le texte comme le fond arrondi (`rounded.rs`).
//!
//! ```text
//! [v3]split[v4][v5];[v5]trim=start=2:end=4,format=yuva420p
//! ,drawbox=…:c=black@0:replace=1
//! ,drawtext=…:fontcolor=0x00000099:borderw=5:bordercolor=0x00000099:x=…+4:y=…+4[v6]
//! ;[v6]gblur=sigma=2.50[v7];[v4][v7]overlay=eof_action=pass:repeatlast=0[v8]
//! ```
//!
//! **La silhouette des glyphes, contour compris**, dans la couleur de
//! l'ombre, décalée, sur une toile transparente, puis floutée — l'alpha
//! avec elle, `gblur` floutant tous les plans. **Jamais le fond** :
//! l'ombre ne porte que sur les glyphes. `drawtext` sait poser une ombre
//! franche (`shadowx`), pas une ombre floue : une ombre sans flou reste à
//! lui (`style.rs`).

use svarog_timeline::Shadow;

use crate::graph::VideoLabel;

use super::super::Builder;
use super::rounded::{Options, pair};
use super::style::color;

impl Builder<'_> {
    /// Pose sur `from` l'ombre `shadow` du texte d'options `drawn` (celles
    /// d'une passe du texte, ses gestes compris, une par image d'un geste
    /// qui change le corps), la branche coupée à la
    /// fenêtre `(start, end)` où le calque se montre ; écrit `to`.
    pub(super) fn soft_shadow(
        &mut self,
        (from, to): (VideoLabel, VideoLabel),
        shadow: Shadow,
        (drawn, (start, end)): (Vec<Options>, (&str, &str)),
    ) {
        let [kept, base, cut, blurred] = [(); 4].map(|()| self.labels.video());
        self.node("split", Vec::new(), (&[from], &[kept, base]));
        let window = vec![pair("start", start), pair("end", end)];
        self.node("trim", window, (&[base], &[cut]));
        let casts = drawn.into_iter().map(|one| cast(one, shadow));
        let painted = self.painted(cut, casts.collect());
        let hundredths = u32::from(shadow.blur_px.max(1)) * 50;
        let sigma = format!("{}.{:02}", hundredths / 100, hundredths % 100);
        let blur = vec![pair("sigma", &sigma)];
        self.node("gblur", blur, (&[painted], &[blurred]));
        let laid = vec![pair("eof_action", "pass"), pair("repeatlast", "0")];
        self.node("overlay", laid, (&[kept, blurred], &[to]));
    }
}

/// Les options du texte `drawn` repeintes dans la couleur de `shadow`,
/// contour compris, et décalées d'autant qu'elle le dit.
fn cast(drawn: Vec<(String, String)>, shadow: Shadow) -> Vec<(String, String)> {
    let ink = color(shadow.color);
    drawn
        .into_iter()
        .map(|(name, value)| match name.as_str() {
            "fontcolor" | "bordercolor" => (name, ink.clone()),
            "x" => (name, format!("{value}+{}", shadow.offset_x_px)),
            "y" => (name, format!("{value}+{}", shadow.offset_y_px)),
            _ => (name, value),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use svarog_timeline::Rgba;

    use super::*;

    #[test]
    fn the_cast_repaints_the_glyphs_and_their_outline_and_shifts_them() {
        let drawn = vec![
            pair("fontcolor", "0xffffffff"),
            pair("borderw", "5"),
            pair("bordercolor", "0x000000ff"),
            pair("x", "w*1/2-text_w/2"),
            pair("y", "h*1/10-text_h/2"),
        ];
        let shadow = Shadow {
            color: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 0x99,
            },
            offset_x_px: 4,
            offset_y_px: 4,
            blur_px: 5,
        };
        assert_eq!(
            cast(drawn, shadow),
            [
                pair("fontcolor", "0x00000099"),
                pair("borderw", "5"),
                pair("bordercolor", "0x00000099"),
                pair("x", "w*1/2-text_w/2+4"),
                pair("y", "h*1/10-text_h/2+4"),
            ]
        );
    }
}
