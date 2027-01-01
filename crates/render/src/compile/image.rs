//! L'image d'un clip posée dans le cadre de la timeline : ramenée à sa
//! résolution et à sa cadence, puis transformée comme le clip le demande
//! (SV-396).
//!
//! Un clip **neutre** garde le graphe d'avant SV-396, à l'octet près :
//!
//! ```text
//! [v4]scale=w=W:h=H:force_original_aspect_ratio=decrease[v5];
//! [v5]pad=w=W:h=H:x=(ow-iw)/2:y=(oh-ih)/2[v6];[v6]fps=fps=R[v7]
//! ```
//!
//! Une correction de couleur (SV-397, `grade.rs`) se pose juste après
//! `scale`, sur l'image seule, dans les deux chaînes.
//!
//! `scale` réduit sans déformer, `pad` centre sur du noir — une source
//! 4:3 dans une timeline 16:9 a ses bandes latérales —, `fps` fixe la
//! cadence.
//!
//! Un clip **transformé** remplace `pad` par une pose, dans cet ordre :
//!
//! ```text
//! [v4]scale=…decrease[v5];[v5]fps=fps=R[v6];[v6]format=pix_fmts=rgba[v7];
//! [v7]drawbox=…:color=black@0:t=fill:replace=1[v8];   un par bord recadré
//! [v8]scale=w=iw*S/100:h=ih*S/100[v9];                 échelle
//! [v9]rotate=a=A*PI/180:ow=rotw(…):oh=roth(…):c=none[v10];  rotation
//! [v10]colorchannelmixer=aa=0.OO[v11];                 opacité
//! color=c=black:s=WxH:r=R[v12];
//! [v12][v11]overlay=x=(W-w)/2+X:y=(H-h)/2+Y:shortest=1[v13]
//! ```
//!
//! **`fps` vient avant la transformation**, et non après comme dans la
//! chaîne neutre : `overlay` cale le calque sur les instants du fond, et
//! un calque à la cadence de la source y serait rééchantillonné par une
//! autre règle que celle de `fps` — d'autres trames choisies qu'au rendu
//! du même clip neutre. Calque et fond partagent ainsi la grille dès le
//! départ.
//!
//! **Le recadrage rend transparent, il ne coupe pas** : `drawbox` en
//! `replace` écrit un noir d'alpha nul sur chaque bord, et l'image garde
//! sa taille et sa place, comme dans Premiere. `rotate` remplit ses coins
//! de transparence (`c=none`, permis par le RGBA), et `colorchannelmixer`
//! multiplie l'alpha par l'opacité.
//!
//! **Le fond est noir sur la piste du fond, transparent au-dessus**
//! (SV-401, `compose.rs`) : sur une piste supérieure, `color` écrit du
//! noir d'alpha nul passé en RGBA, et `overlay` compose en `format=rgb`
//! pour garder cet alpha ; un clip neutre y passe en RGBA avant `pad`,
//! dont les bandes sont alors transparentes. La piste du dessous se voit
//! ainsi partout où l'image du clip n'est pas, ou pas entière. `color`
//! sans durée s'arrête avec le calque (`shortest=1`), et l'épinglage qui
//! suit (`pin.rs`) fixe le compte de trames.

use svarog_timeline::{Clip, Pose, Timecode, Transform};

use crate::graph::{FilterNode, VideoLabel};

use super::Builder;
use super::compose::Ground;
use super::time::rate;

impl Builder<'_> {
    /// `[label]` à la résolution et à la cadence de la timeline, l'image
    /// de `clip` corrigée (`grade.rs`) puis transformée ; la branche
    /// commence à `origin` dans le clip, ce qui cale ses images clés
    /// (`motion.rs`, SV-422).
    pub(super) fn fit(&mut self, label: VideoLabel, clip: &Clip, origin: Timecode) -> VideoLabel {
        let (width, height) = self.settings.resolution();
        let (width, height) = (width.to_string(), height.to_string());
        let scaled = self.video_node(
            "scale",
            [
                ("w", width.as_str()),
                ("h", height.as_str()),
                ("force_original_aspect_ratio", "decrease"),
            ],
            label,
        );
        let scaled = self.graded(scaled, clip.color);
        let scaled = self.effected(scaled, &clip.video_effects, origin);
        let scaled = self.added_video(scaled, clip);
        let cadence = rate(self.settings.frame_rate());
        // Une image en partie transparente (SV-447) se pose sur le fond du
        // cadre, comme une image transformée : sur la piste du fond, son
        // dehors devient noir ; au-dessus, il laisse voir la piste du dessous.
        if !posed_as_is(&clip.transform) || clip.video_effects.cuts_out() {
            let timed = self.video_node("fps", [("fps", cadence.as_str())], scaled);
            return match clip.transform.pose() {
                Some(pose) => self.transformed(timed, pose),
                None => self.animated(timed, &clip.transform, origin),
            };
        }
        let padded = self.padded(scaled);
        self.video_node("fps", [("fps", cadence.as_str())], padded)
    }

    /// `[label]` centré dans le cadre. Sur une piste supérieure, les
    /// bandes sont transparentes : l'image passe d'abord en RGBA, sans
    /// quoi `pad` n'aurait pas d'alpha où écrire.
    fn padded(&mut self, label: VideoLabel) -> VideoLabel {
        let (width, height) = self.settings.resolution();
        let mut args = vec![
            ("w", width.to_string()),
            ("h", height.to_string()),
            ("x", "(ow-iw)/2".to_owned()),
            ("y", "(oh-ih)/2".to_owned()),
        ];
        let label = if self.ground == Ground::Clear {
            args.push(("color", self.ground.black().to_owned()));
            self.video_node("format", [("pix_fmts", "rgba")], label)
        } else {
            label
        };
        self.video_node("pad", args, label)
    }

    /// `[label]`, l'image ramenée au cadre, recadrée, mise à l'échelle,
    /// tournée, rendue translucide puis posée sur le fond du cadre.
    fn transformed(&mut self, label: VideoLabel, transform: Pose) -> VideoLabel {
        let mut layer = self.video_node("format", [("pix_fmts", "rgba")], label);
        for (edge, share) in crops(transform) {
            layer = self.cropped(layer, edge, share);
        }
        let scale = transform.scale.value();
        if scale != 100 {
            let w = format!("iw*{scale}/100");
            let h = format!("ih*{scale}/100");
            layer = self.video_node("scale", [("w", w), ("h", h)], layer);
        }
        let degrees = transform.rotation.value();
        if degrees != 0 {
            layer = self.video_node("rotate", rotation(degrees), layer);
        }
        let opacity = transform.opacity.value();
        if opacity != 100 {
            let alpha = format!("{}.{:02}", opacity / 100, opacity % 100);
            layer = self.video_node("colorchannelmixer", [("aa", alpha)], layer);
        }
        let x = format!("{:+}", transform.x.value());
        let y = format!("{:+}", transform.y.value());
        self.placed(layer, [&x, &y])
    }

    /// `[layer]` dont le bord `edge` perd `share` centièmes, rendus
    /// transparents.
    fn cropped(&mut self, layer: VideoLabel, edge: Edge, share: i32) -> VideoLabel {
        let kept = 100 - share;
        let (x, y, w, h) = match edge {
            Edge::Top => (
                "0".into(),
                "0".into(),
                "iw".into(),
                format!("ih*{share}/100"),
            ),
            Edge::Bottom => (
                "0".into(),
                format!("ih*{kept}/100"),
                "iw".into(),
                format!("ih*{share}/100"),
            ),
            Edge::Left => (
                "0".into(),
                "0".into(),
                format!("iw*{share}/100"),
                "ih".into(),
            ),
            Edge::Right => (
                format!("iw*{kept}/100"),
                "0".into(),
                format!("iw*{share}/100"),
                "ih".into(),
            ),
        };
        let args: [(&str, String); 7] = [
            ("x", x),
            ("y", y),
            ("w", w),
            ("h", h),
            ("color", "black@0".into()),
            ("t", "fill".into()),
            ("replace", "1".into()),
        ];
        self.video_node("drawbox", args, layer)
    }

    /// `[layer]` posé sur le fond du cadre, son centre décalé de
    /// `offset` pixels du centre du cadre, chaque décalage écrit signé
    /// (`+12`, `-4`, `+(…)`).
    ///
    /// Sur une piste supérieure le fond est transparent, et `overlay`
    /// doit le rester : en `format=rgb` il compose en RGBA et garde
    /// l'alpha de son fond, quand son `yuv420` par défaut le jetterait et
    /// rendrait opaque tout le cadre.
    pub(super) fn placed(&mut self, layer: VideoLabel, offset: [&str; 2]) -> VideoLabel {
        let canvas = self.canvas();
        let mut args = vec![
            ("x", format!("(W-w)/2{}", offset[0])),
            ("y", format!("(H-h)/2{}", offset[1])),
            ("shortest", "1".to_owned()),
        ];
        if self.ground == Ground::Clear {
            args.push(("format", "rgb".to_owned()));
        }
        let out = self.labels.video();
        self.graph.nodes.push(FilterNode::new(
            "overlay",
            args,
            [canvas.into(), layer.into()],
            [out.into()],
        ));
        out
    }

    /// Le fond du cadre, sans fin : noir sur la piste du fond, noir
    /// d'alpha nul en RGBA sur une piste supérieure.
    fn canvas(&mut self) -> VideoLabel {
        let (width, height) = self.settings.resolution();
        let canvas = self.labels.video();
        self.graph.nodes.push(FilterNode::new(
            "color",
            [
                ("c", self.ground.black().to_owned()),
                ("s", format!("{width}x{height}")),
                ("r", rate(self.settings.frame_rate())),
            ],
            [],
            [canvas.into()],
        ));
        if self.ground == Ground::Clear {
            return self.video_node("format", [("pix_fmts", "rgba")], canvas);
        }
        canvas
    }
}

/// Vrai pour une image ni déplacée, ni recadrée, ni translucide : son
/// mode de fusion se joue à la composition des pistes (`blend.rs`), pas
/// dans la branche du clip.
fn posed_as_is(transform: &Transform) -> bool {
    *transform
        == Transform {
            blend: transform.blend,
            ..Transform::IDENTITY
        }
}

/// Un bord de l'image.
#[derive(Clone, Copy)]
enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Les bords que `transform` recadre, et de combien de centièmes.
fn crops(transform: Pose) -> impl Iterator<Item = (Edge, i32)> {
    [
        (Edge::Top, transform.crop_top),
        (Edge::Bottom, transform.crop_bottom),
        (Edge::Left, transform.crop_left),
        (Edge::Right, transform.crop_right),
    ]
    .into_iter()
    .map(|(edge, share)| (edge, share.value()))
    .filter(|&(_, share)| share > 0)
}

/// Les options de `rotate` pour `degrees` degrés dans le sens horaire :
/// le cadre de sortie contient l'image tournée entière, ses coins
/// transparents.
fn rotation(degrees: i32) -> [(&'static str, String); 4] {
    let angle = format!("{degrees}*PI/180");
    [
        ("a", angle.clone()),
        ("ow", format!("rotw({angle})")),
        ("oh", format!("roth({angle})")),
        ("c", "none".to_owned()),
    ]
}
