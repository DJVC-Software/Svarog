//! L'entrée et la sortie animées d'un calque en expressions de `drawtext`
//! (SV-427) : l'opacité, le corps et un décalage, fonctions de `t`.
//!
//! ```text
//! alpha=clip((t-2)/0.5,0,1):fontsize=64*(1.25-0.25*clip((t-2)/0.12,0,1))
//! ```
//!
//! Mesuré sur ffmpeg 9 : `fontsize`, `alpha`, `x` et `y` se réévaluent à
//! chaque trame, et `text_w`/`text_h` suivent le corps de la trame — un
//! bloc qui grandit reste posé sur son ancre. Le corps ne s'écrit
//! pourtant jamais en fonction de `t` dans un nœud : le ffmpeg 8.0.1
//! d'Ubuntu 26.04 en meurt, et `frames.rs` pose un nœud par image du
//! geste, l'expression de [`scale_at`] prise à l'instant de cette image
//! (SV-516). Chaque geste donne une
//! avancée `p`, de 0 au début de l'entrée (ou à la fin de la sortie) à 1
//! en place ; la sortie est l'entrée jouée à rebours. Les deux se
//! composent : opacités et corps se multiplient, décalages s'ajoutent.
//!
//! La machine à écrire ne passe pas par ici : elle découpe le texte
//! (`typed.rs`).

use svarog_timeline::{Animation, AnimationKind, TextLayer};

/// Ce que les gestes d'un calque changent ; `None` laisse l'option telle
/// qu'un calque immobile l'écrit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Moving {
    /// L'opacité, de 0 à 1.
    pub(super) alpha: Option<String>,
    /// Le facteur du corps.
    pub(super) scale: Option<String>,
    /// Le décalage horizontal, en pixels de l'image.
    pub(super) dx: Option<String>,
    /// Le décalage vertical.
    pub(super) dy: Option<String>,
}

/// Les instants du calque dans le flux rendu, en secondes écrites.
#[derive(Debug, Clone)]
pub(super) struct Clock {
    /// Son début.
    pub(super) start: String,
    /// Sa fin.
    pub(super) end: String,
}

/// Ce qu'un geste fait à une avancée `p` : l'opacité, le corps, et un
/// décalage d'arrivée en fractions de la largeur et de la hauteur.
struct Effect {
    fades: bool,
    scale: Option<String>,
    shift: Option<(i8, i8)>,
    falls: bool,
}

/// Les expressions des gestes de `layer`, aux instants de `clock`.
pub(super) fn moving(layer: &TextLayer, clock: &Clock) -> Moving {
    composed(layer, clock, "t")
}

/// Le facteur du corps de `layer` à l'instant `at`, une expression sans
/// `t` ; `None` si aucun geste ne touche au corps.
pub(super) fn scale_at(layer: &TextLayer, clock: &Clock, at: &str) -> Option<String> {
    composed(layer, clock, at).scale
}

/// Vrai si le geste `kind` change le corps.
pub(super) fn scales(kind: AnimationKind) -> bool {
    effect(kind, "").scale.is_some()
}

/// Les expressions des gestes de `layer`, le temps lu dans `time`.
fn composed(layer: &TextLayer, clock: &Clock, time: &str) -> Moving {
    let entrance = layer.motion.entrance.map(|animation| {
        let p = format!("clip(({time}-{})/{},0,1)", clock.start, length(animation));
        (animation.kind, p, 1)
    });
    let exit = layer.motion.exit.map(|animation| {
        let p = format!("clip(({}-{time})/{},0,1)", clock.end, length(animation));
        (animation.kind, p, -1)
    });
    let mut moving = Moving::default();
    for (kind, p, sign) in entrance.into_iter().chain(exit) {
        apply(&mut moving, kind, &p, sign);
    }
    moving
}

/// La durée de `animation`, en secondes écrites.
fn length(animation: Animation) -> String {
    let duration = animation.duration();
    format!("({}/{})", duration.num(), duration.den())
}

/// Compose le geste `kind` d'avancée `p` dans `moving` ; `sign` vaut 1 à
/// l'entrée, -1 à la sortie, qui part du côté où l'entrée arrive.
fn apply(moving: &mut Moving, kind: AnimationKind, p: &str, sign: i8) {
    let effect = effect(kind, p);
    let eased = format!("(1-pow(1-{p},3))");
    if effect.fades {
        moving.alpha = Some(times(moving.alpha.take(), p));
    }
    if let Some(scale) = effect.scale {
        moving.scale = Some(times(moving.scale.take(), &scale));
    }
    if let Some((x, y)) = effect.shift {
        let away = |axis: i8, side: &str| {
            let factor = -i16::from(axis) * i16::from(sign);
            format!("({factor}*{side}/8*(1-{eased}))")
        };
        if x != 0 {
            moving.dx = Some(plus(moving.dx.take(), &away(x, "w")));
        }
        if y != 0 {
            moving.dy = Some(plus(moving.dy.take(), &away(y, "h")));
        }
    }
    if effect.falls {
        let fall = format!("(-h/8*pow(1-{p},2)*abs(cos(3*PI*{p})))");
        moving.dy = Some(plus(moving.dy.take(), &fall));
    }
}

/// Le geste `kind`, d'avancée `p`.
fn effect(kind: AnimationKind, p: &str) -> Effect {
    let slide = |x, y| Effect {
        fades: true,
        shift: Some((x, y)),
        ..still_like()
    };
    match kind {
        AnimationKind::Fade => Effect {
            fades: true,
            ..still_like()
        },
        AnimationKind::SlideUp => slide(0, -1),
        AnimationKind::SlideDown => slide(0, 1),
        AnimationKind::SlideLeft => slide(-1, 0),
        AnimationKind::SlideRight => slide(1, 0),
        AnimationKind::Zoom => Effect {
            fades: true,
            scale: Some(format!("(1/2+1/2*{p})")),
            ..still_like()
        },
        AnimationKind::Pop => Effect {
            scale: Some(format!("(5/4-1/4*{p})")),
            ..still_like()
        },
        AnimationKind::Bounce => Effect {
            falls: true,
            ..still_like()
        },
        AnimationKind::Typewriter => still_like(),
    }
}

/// Un effet qui ne fait rien, sur lequel chaque geste pose le sien.
const fn still_like() -> Effect {
    Effect {
        fades: false,
        scale: None,
        shift: None,
        falls: false,
    }
}

/// `before` multiplié par `factor`.
fn times(before: Option<String>, factor: &str) -> String {
    before.map_or_else(|| factor.to_owned(), |before| format!("{before}*{factor}"))
}

/// `before` augmenté de `term`.
fn plus(before: Option<String>, term: &str) -> String {
    before.map_or_else(|| term.to_owned(), |before| format!("{before}+{term}"))
}

#[cfg(test)]
mod tests;
