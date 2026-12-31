//! Les gestes d'un calque à un instant donné (SV-470) : les expressions de
//! `motion.rs` évaluées en nombres, pour qui dessine le titre sans ffmpeg —
//! la fenêtre pendant la lecture.
//!
//! **Les deux s'écrivent ici côte à côte** : chaque geste donne une avancée
//! `p`, de 0 au début de l'entrée (ou à la fin de la sortie) à 1 en place ;
//! les opacités et les corps se multiplient, les décalages s'ajoutent,
//! exactement comme `motion.rs` compose ses expressions. Du nombre à
//! l'affichage seulement : le temps arrive en secondes, déjà lu.
//!
//! La machine à écrire n'y est pas : elle découpe le texte (`typed.rs`), et
//! qui ne sait pas la dessiner la laisse au rendu.

use std::f64::consts::PI;

use svarog_timeline::{AnimationKind, TextLayer};

/// Ce que les gestes d'un calque font à un instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// L'opacité, de 0 à 1.
    pub alpha: f64,
    /// Le facteur du corps.
    pub scale: f64,
    /// Le décalage horizontal, en fraction de la largeur de l'image.
    pub dx: f64,
    /// Le décalage vertical, en fraction de la hauteur.
    pub dy: f64,
}

impl Moment {
    /// Un calque immobile.
    pub const STILL: Self = Self {
        alpha: 1.0,
        scale: 1.0,
        dx: 0.0,
        dy: 0.0,
    };
}

/// Les gestes de `layer`, `since` secondes après son début et `until`
/// secondes avant sa fin.
#[must_use]
pub fn moment(layer: &TextLayer, since: f64, until: f64) -> Moment {
    let length = |animation: svarog_timeline::Animation| {
        let duration = animation.duration();
        #[expect(clippy::cast_precision_loss, reason = "une durée d'affichage")]
        let seconds = duration.num() as f64 / f64::from(duration.den().get());
        seconds
    };
    let progress = |done: f64, of: f64| {
        if of <= 0.0 {
            1.0
        } else {
            (done / of).clamp(0.0, 1.0)
        }
    };
    let entrance = layer
        .motion
        .entrance
        .map(|it| (it.kind, progress(since, length(it)), 1.0));
    let exit = layer
        .motion
        .exit
        .map(|it| (it.kind, progress(until, length(it)), -1.0));
    let mut moment = Moment::STILL;
    for (kind, p, sign) in entrance.into_iter().chain(exit) {
        apply(&mut moment, kind, p, sign);
    }
    moment
}

/// Compose le geste `kind` d'avancée `p` dans `moment` ; `sign` vaut 1 à
/// l'entrée, -1 à la sortie (`motion.rs`, `apply`).
fn apply(moment: &mut Moment, kind: AnimationKind, p: f64, sign: f64) {
    let eased = 1.0 - (1.0 - p).powi(3);
    let away = |axis: f64| -axis * sign / 8.0 * (1.0 - eased);
    let mut slide = |x: f64, y: f64| {
        moment.alpha *= p;
        moment.dx += away(x);
        moment.dy += away(y);
    };
    match kind {
        AnimationKind::Fade => moment.alpha *= p,
        AnimationKind::SlideUp => slide(0.0, -1.0),
        AnimationKind::SlideDown => slide(0.0, 1.0),
        AnimationKind::SlideLeft => slide(-1.0, 0.0),
        AnimationKind::SlideRight => slide(1.0, 0.0),
        AnimationKind::Zoom => {
            moment.alpha *= p;
            moment.scale *= 0.5 + 0.5 * p;
        }
        AnimationKind::Pop => moment.scale *= 1.25 - 0.25 * p,
        AnimationKind::Bounce => {
            moment.dy += -1.0 / 8.0 * (1.0 - p).powi(2) * (3.0 * PI * p).cos().abs();
        }
        AnimationKind::Typewriter => {}
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Align, Animation, Finish, IdGen, Rgba, TextStyle, TimeRange, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Un titre de deux secondes qui entre par `entrance`.
    fn entering(entrance: AnimationKind) -> Result<TextLayer, Box<dyn StdError>> {
        let range = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
        let style = TextStyle {
            font_family: "DejaVu Sans".to_owned(),
            size_px: 64,
            color: Rgba {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
            outline: None,
            background: None,
            align: Align::Center,
            finish: Finish::default(),
        };
        let mut layer = TextLayer::new(IdGen::new().fresh()?, range, "Titre", style)?;
        layer.motion.entrance = Some(Animation::new(entrance, Timecode::new(1, 2)?)?);
        Ok(layer)
    }

    #[test]
    fn a_still_layer_is_whole_and_in_place() -> TestResult {
        let mut layer = entering(AnimationKind::Fade)?;
        layer.motion.entrance = None;
        assert_eq!(moment(&layer, 0.0, 2.0), Moment::STILL);
        Ok(())
    }

    #[test]
    fn a_fade_is_half_seen_halfway_through_its_entrance() -> TestResult {
        let at = moment(&entering(AnimationKind::Fade)?, 0.25, 1.75);
        assert!((at.alpha - 0.5).abs() < 1e-9, "{at:?}");
        Ok(())
    }

    #[test]
    fn a_pop_starts_a_quarter_larger_and_lands_at_its_size() -> TestResult {
        let layer = entering(AnimationKind::Pop)?;
        assert!((moment(&layer, 0.0, 2.0).scale - 1.25).abs() < 1e-9);
        assert!((moment(&layer, 0.5, 1.5).scale - 1.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn a_slide_up_arrives_from_an_eighth_below() -> TestResult {
        let at = moment(&entering(AnimationKind::SlideUp)?, 0.0, 2.0);
        assert!((at.dy - 0.125).abs() < 1e-9, "{at:?}");
        assert!(at.alpha.abs() < 1e-9);
        Ok(())
    }
}
