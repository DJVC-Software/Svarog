//! Une piste supérieure fondue dans ce qu'elle recouvre (SV-521) : le
//! mode de fusion de chaque clip, à ses trames.
//!
//! Une piste dont aucun clip montré n'a de mode garde le seul `overlay`
//! d'avant (`compose.rs`). Sinon, pour une piste dont un clip est en
//! écran et un autre en produit :
//!
//! ```text
//! [v2]split=outputs=3[v30][v31][v32];[v21]split=outputs=3[v33][v34][v35];
//! [v30][v33]overlay=eof_action=pass:format=rgb:enable=not(…)[v36];
//! [v31]format=pix_fmts=gbrap[v37];[v34]format=pix_fmts=gbrap[v38];
//! [v37][v38]blend=c0_mode=screen:…:c3_mode=multiply:enable=…[v39];
//! [v36][v39]overlay=eof_action=pass:format=rgb:enable=…[v40];
//! …                                            le produit, de même
//! ```
//!
//! **Le dessous est la première entrée de `blend`**, le clip la seconde :
//! ffmpeg prend sa première entrée pour base de la superposition et de la
//! lumière douce, et la norme du W3C la couleur du dessous. Les autres
//! modes ne dépendent pas de l'ordre.
//!
//! **L'alpha du clip passe par `blend`** : le dessous est opaque (la
//! piste du fond l'est, et chaque piste posée dessus le garde), si bien
//! que le produit des alphas est celui du clip. `overlay` pose ensuite ce
//! résultat sur le dessous par cet alpha : là où le clip est recadré,
//! tourné ou transparent, le dessous reste ; à 50 % d'opacité, la moitié
//! du résultat du mode. `blend` travaille plan par plan : tout passe en
//! RGB planaire (`gbrap`), et les `overlay` composent en RGB, pour qu'un
//! mode ne mêle pas luminance et chrominance.
//!
//! **Chaque mode vaut sur les trames de ses clips**, comptées depuis le
//! début du rendu (`n`, sans flottant ni arrondi d'instant) : une pièce
//! commence à la première trame qui ne la précède pas. Hors de ces
//! trames, `blend` et son `overlay` sont éteints ; la part normale de la
//! piste l'est sur toutes. Les pièces sont celles de toutes les pistes,
//! si bien qu'un fondu entre deux clips de modes différents change de
//! mode à sa coupe.
//!
//! **Sur la piste du fond, le mode ne fait rien** : il n'y a rien dessous
//! à quoi se mêler, comme un calque seul dans un logiciel d'image.

use svarog_timeline::{Blend, FrameRate, TimeRange, Timecode, Track};

use crate::domain::{Error, overflow};
use crate::graph::{FilterNode, Label, VideoLabel};

use super::transitions::Plan;
use super::{Builder, track};

/// Un mode et les trames où il vaut : `[début, fin)` de chaque pièce.
pub(super) struct Blended {
    mode: Blend,
    frames: Vec<(i64, i64)>,
}

/// Les modes de `track` autres que normal, chacun avec ses trames dans
/// le rendu de `plan` ; vide si tous ses clips montrés sont normaux.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si un numéro de trame sort de `i64`.
pub(super) fn blended(track: &Track, plan: &Plan, rate: FrameRate) -> Result<Vec<Blended>, Error> {
    let mut modes: Vec<Blended> = Vec::new();
    for piece in &plan.pieces {
        let Some(clip) = track::clip_at(track, piece.start()) else {
            continue;
        };
        let mode = clip.transform.blend;
        if mode.is_normal() {
            continue;
        }
        let frames = frames(*piece, plan.rendered, rate)?;
        match modes.iter_mut().find(|blended| blended.mode == mode) {
            Some(blended) => blended.frames.push(frames),
            None => modes.push(Blended {
                mode,
                frames: vec![frames],
            }),
        }
    }
    Ok(modes)
}

/// Les trames `[début, fin)` de `piece`, comptées depuis le début de
/// `rendered`.
fn frames(piece: TimeRange, rendered: TimeRange, rate: FrameRate) -> Result<(i64, i64), Error> {
    let first = |at: Timecode| -> Result<i64, Error> {
        let offset = at.checked_sub(rendered.start()).map_err(overflow)?;
        let back = Timecode::ZERO.checked_sub(offset).map_err(overflow)?;
        let floor = back.frame_containing(rate).map_err(overflow)?;
        Ok(-floor)
    };
    Ok((first(piece.start())?, first(piece.end())?))
}

/// L'expression vraie sur les trames de `frames`.
fn during(frames: &[(i64, i64)]) -> String {
    frames
        .iter()
        .map(|(start, end)| format!("gte(n,{start})*lt(n,{end})"))
        .collect::<Vec<_>>()
        .join("+")
}

/// Le nom du mode chez `blend`.
const fn mode_name(mode: Blend) -> &'static str {
    match mode {
        Blend::Normal => "normal",
        Blend::Multiply => "multiply",
        Blend::Overlay => "overlay",
        Blend::Screen => "screen",
        Blend::Lighten => "lighten",
        Blend::Darken => "darken",
        Blend::Difference => "difference",
        Blend::SoftLight => "softlight",
    }
}

impl Builder<'_> {
    /// Écrit `out` : `layer` posé sur `below`, chacun de ses `modes`
    /// fondu sur ses trames, le reste posé normalement.
    pub(super) fn fused(
        &mut self,
        (below, layer): (VideoLabel, VideoLabel),
        modes: &[Blended],
        out: VideoLabel,
    ) {
        let unders = self.split(below, modes.len() + 1);
        let overs = self.split(layer, modes.len() + 1);
        let all: Vec<String> = modes
            .iter()
            .map(|blended| during(&blended.frames))
            .collect();
        let normal = format!("not({})", all.join("+"));
        let last = modes.len();
        let target = |index: usize, builder: &mut Self| {
            if index == last {
                out
            } else {
                builder.labels.video()
            }
        };
        let first = target(0, self);
        self.laid_when((unders[0], overs[0]), &normal, first);
        let mut image = first;
        for (index, (blended, when)) in modes.iter().zip(&all).enumerate() {
            let pair = (unders[index + 1], overs[index + 1]);
            let mixed = self.blend_node(pair, blended.mode, when);
            let next = target(index + 1, self);
            self.laid_when((image, mixed), when, next);
            image = next;
        }
    }

    /// `over` fondu dans `under` par `mode`, sur les trames où `when` est
    /// vrai ; le résultat porte l'alpha de `over`.
    fn blend_node(
        &mut self,
        (under, over): (VideoLabel, VideoLabel),
        mode: Blend,
        when: &str,
    ) -> VideoLabel {
        let under = self.video_node("format", [("pix_fmts", "gbrap")], under);
        let over = self.video_node("format", [("pix_fmts", "gbrap")], over);
        let mixed = self.labels.video();
        // `all_mode` l'emporterait sur `c3_mode` : chaque couche se nomme,
        // l'alpha à part.
        let mode = mode_name(mode);
        let args = [
            ("c0_mode", mode),
            ("c1_mode", mode),
            ("c2_mode", mode),
            ("c3_mode", "multiply"),
            ("enable", when),
        ];
        self.graph.nodes.push(FilterNode::new(
            "blend",
            args,
            [under.into(), over.into()],
            [mixed.into()],
        ));
        mixed
    }

    /// `count` copies de `label`.
    fn split(&mut self, label: VideoLabel, count: usize) -> Vec<VideoLabel> {
        let copies: Vec<VideoLabel> = (0..count).map(|_| self.labels.video()).collect();
        self.graph.nodes.push(FilterNode::new(
            "split",
            [("outputs", count.to_string())],
            [label.into()],
            copies.iter().map(|&copy| Label::from(copy)),
        ));
        copies
    }

    /// Écrit `out` : `layer` posé sur `below` en RGB, sur les seules
    /// trames où `when` est vrai.
    fn laid_when(&mut self, (below, layer): (VideoLabel, VideoLabel), when: &str, out: VideoLabel) {
        self.graph.nodes.push(FilterNode::new(
            "overlay",
            [("eof_action", "pass"), ("format", "rgb"), ("enable", when)],
            [below.into(), layer.into()],
            [out.into()],
        ));
    }
}
