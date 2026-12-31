//! La place qu'une réplique prend à l'image, lue sur son plan (SV-479) :
//! ses lignes, une hauteur de ligne chacune au-dessus de leur bas, leur
//! largeur centrée sur leur milieu, le mot dit à son échelle, et le bord
//! du texte tout autour.
//!
//! **Arrondie vers l'extérieur** au pour cent entier : une place qui évite
//! la zone arrondie évite le vrai texte.

use svarog_render::{CaptionPlan, Edge, FaceMetrics, Spot};
use svarog_timeline::Area;

/// La part de la largeur qu'une ligne prend sans police mesurée.
const UNMEASURED_PERCENT: u32 = 80;

/// Une étendue en pixels : gauche, haut, droite, bas.
type Extent = (u32, u32, u32, u32);

/// La place, en pour cent de l'image, des instants de la réplique de rang
/// `cue` ; `None` s'il n'y en a aucun.
pub(super) fn block(plan: &CaptionPlan, cue: usize, face: &FaceMetrics) -> Option<Area> {
    let mut extent: Option<Extent> = None;
    let line = face.ass_size(plan.size);
    for beat in plan.beats.iter().filter(|beat| beat.cues.start == cue) {
        for written in &beat.lines {
            let half = width(plan, face, &written.text) / 2;
            let (x, bottom) = written.at;
            grow(
                &mut extent,
                (
                    x.saturating_sub(half),
                    bottom.saturating_sub(line),
                    x + half,
                    bottom,
                ),
            );
        }
        if let Some(spot) = &beat.spot {
            grow(&mut extent, spoken(plan, face, spot));
        }
    }
    let pad = pad(plan);
    let (left, top, right, bottom) = extent?;
    Some(percent(
        (
            left.saturating_sub(pad),
            top.saturating_sub(pad),
            right + pad,
            bottom + pad,
        ),
        plan.frame,
    ))
}

/// La place du mot dit `spot`, centré sur son milieu, à son échelle.
fn spoken(plan: &CaptionPlan, face: &FaceMetrics, spot: &Spot) -> Extent {
    let grown = |scale: i32| u32::try_from(scale.max(100)).unwrap_or(100);
    let tall = face.ass_size(plan.size) * grown(spot.scale.1) / 200;
    let wide = width(plan, face, &spot.text) * grown(spot.scale.0) / 200;
    let (x, y) = spot.at;
    (
        x.saturating_sub(wide),
        y.saturating_sub(tall),
        x + wide,
        y + tall,
    )
}

/// La largeur de `text` au corps du plan.
fn width(plan: &CaptionPlan, face: &FaceMetrics, text: &str) -> u32 {
    if face.units_per_em == 0 {
        return plan.frame.0 * UNMEASURED_PERCENT / 100;
    }
    face.width(text, plan.size)
}

/// `extent` agrandi de `more`.
fn grow(extent: &mut Option<Extent>, more: Extent) {
    *extent = Some(extent.map_or(more, |(left, top, right, bottom)| {
        (
            left.min(more.0),
            top.min(more.1),
            right.max(more.2),
            bottom.max(more.3),
        )
    }));
}

/// Ce que le bord, l'ombre franche et l'ombre douce ajoutent autour des
/// glyphes, en pixels.
fn pad(plan: &CaptionPlan) -> u32 {
    let edge = match plan.dress.edge {
        Edge::Bare => 0,
        Edge::Outline { width, .. } => width,
        Edge::Box { padding, .. } => padding,
    };
    let shadow = plan.dress.shadow.map_or(0, |(depth, _)| depth);
    let shade = plan.shade.map_or(0, |shade| {
        let offset = shade
            .offset
            .0
            .unsigned_abs()
            .max(shade.offset.1.unsigned_abs());
        offset + shade.blur + shade.width
    });
    u32::from(edge) + u32::from(shadow) + u32::from(shade)
}

/// `extent` en pour cent de `frame`, élargi au pour cent entier.
fn percent((left, top, right, bottom): Extent, (width, height): (u32, u32)) -> Area {
    let down = |pixels: u32, of: u32| i64::from(pixels.saturating_mul(100) / of.max(1));
    let up = |pixels: u32, of: u32| i64::from(pixels.saturating_mul(100).div_ceil(of.max(1)));
    let (x, y) = (down(left, width), down(top, height));
    Area {
        x,
        y,
        w: up(right, width).min(100) - x,
        h: up(bottom, height).min(100) - y,
    }
}
