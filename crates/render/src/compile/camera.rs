//! La caméra qui bouge sur l'image d'un clip (SV-431) : punchs,
//! tremblements et pulsation, après que l'image est posée dans le cadre
//! (`image.rs`, `motion.rs`) — la caméra filme le cadre composé, images
//! clés comprises.
//!
//! Un clip immobile, ou dont aucun mouvement ne tombe sur la branche, ne
//! reçoit rien : son graphe reste celui d'avant SV-431. Sinon :
//!
//! ```text
//! [v7]format=pix_fmts=rgba[v8];
//! [v8]rotate=a=(R)*PI/180:c=none[v9];                 si un tremblement
//! [v9]scale=w=iw*(Z):h=ih*(Z):eval=frame[v10];
//! color=…[v11];[v11][v10]overlay=x=(W-w)/2+(X):y=(H-h)/2+(Y):…[v12]
//! ```
//!
//! **Jamais de bord noir.** Un cadre `W×H` tourné de `θ`, grandi de `Z`
//! et décalé de `(X, Y)`, couvre encore le cadre si `Z ≥ cos θ + q·sin θ +
//! 2(|X| + |Y|)/m`, `q` le rapport du grand côté au petit, `m` le petit :
//! la projection du cadre sur chaque axe de l'image tournée doit tenir
//! dans sa moitié. Le zoom est le plus grand de celui voulu et de cette
//! couverture.
//!
//! **Le temps est celui de la piste** : `t` part de zéro au début de la
//! branche, qui commence à `origin` dans le clip, lui-même posé à
//! `position` ; `C = t + position + origin`.

use svarog_timeline::{Clip, Motion, TimeRange};

use crate::graph::VideoLabel;

use super::Builder;
use super::curve::clock;
use super::time::rate;

mod curves;

use self::curves::{Axis, Frame, shake, zoom};

impl Builder<'_> {
    /// `[label]`, l'image cadrée de `clip`, filmée par sa caméra ; telle
    /// quelle si aucun mouvement ne tombe sur la branche, qui couvre
    /// `branch` du clip, en temps du clip.
    pub(super) fn filmed(
        &mut self,
        label: VideoLabel,
        clip: &Clip,
        branch: TimeRange,
    ) -> VideoLabel {
        let motion = &clip.motion;
        if motion.is_still() {
            return label;
        }
        // Un instant hors de l'étendue de `Timecode` ne tombe sur aucun
        // mouvement : la branche reste telle quelle.
        let shifted = clip.position.checked_add(branch.start());
        let Some(span) = shifted
            .ok()
            .and_then(|base| TimeRange::new(base, branch.duration()).ok())
        else {
            return label;
        };
        let base = span.start();
        let (width, height) = self.settings.resolution();
        let cadence = rate(self.settings.frame_rate());
        let now = clock("t", base);
        let frame = Frame {
            clock: &now,
            rate: &cadence,
            short: width.min(height),
        };
        let Some(shot) = Shot::of(motion, span, &frame, (width, height)) else {
            return label;
        };
        self.shot(label, &shot)
    }

    /// `[label]` tourné, grandi et décalé comme `shot` le dit.
    fn shot(&mut self, label: VideoLabel, shot: &Shot) -> VideoLabel {
        let mut layer = self.video_node("format", [("pix_fmts", "rgba")], label);
        if let Some(turn) = &shot.turn {
            let args = [("a", format!("({turn})*PI/180")), ("c", "none".to_owned())];
            layer = self.video_node("rotate", args, layer);
        }
        let args = [
            ("w", format!("iw*({})", shot.zoom)),
            ("h", format!("ih*({})", shot.zoom)),
            ("eval", "frame".to_owned()),
        ];
        layer = self.video_node("scale", args, layer);
        let x = format!("+({})", shot.x);
        let y = format!("+({})", shot.y);
        self.placed(layer, [&x, &y])
    }
}

/// Le mouvement d'une branche, chaque membre en expression de son temps.
struct Shot {
    /// Le zoom, couverture comprise.
    zoom: String,
    /// La rotation en degrés ; `None` sans tremblement.
    turn: Option<String>,
    /// Le décalage vers la droite, en pixels.
    x: String,
    /// Le décalage vers le bas, en pixels.
    y: String,
}

impl Shot {
    /// Le mouvement de `motion` sur `span` ; `None` si rien n'y tombe.
    fn of(motion: &Motion, span: TimeRange, frame: &Frame<'_>, size: (u32, u32)) -> Option<Self> {
        let wanted = zoom(motion, span, frame.clock);
        let turn = shake(motion, span, frame, Axis::Turn);
        let (Some(x), Some(y), Some(turn)) = (
            shake(motion, span, frame, Axis::X),
            shake(motion, span, frame, Axis::Y),
            turn,
        ) else {
            return wanted.map(|zoom| Self {
                zoom,
                turn: None,
                x: "0".to_owned(),
                y: "0".to_owned(),
            });
        };
        let (long, short) = (size.0.max(size.1), size.0.min(size.1));
        let cover = format!(
            "cos(abs({turn})*PI/180)+{long}/{short}*sin(abs({turn})*PI/180)+2*(abs({x})+abs({y}))/{short}"
        );
        let zoom = wanted.map_or_else(|| cover.clone(), |wanted| format!("max({wanted},{cover})"));
        Some(Self {
            zoom,
            turn: Some(turn),
            x,
            y,
        })
    }
}
