//! Ce qu'un clip montre de son média (SV-395) : la bande de ses images pour
//! un clip vidéo, sa forme d'onde pour un clip audio, comme Premiere,
//! Resolve ou `CapCut` les dessinent.
//!
//! **Rien n'attend.** Les images et les pics viennent de l'album
//! (`album.rs`), qui rend ce qu'il a et note ce qui manque ; une case sans
//! image garde la teinte du pavé, une forme d'onde absente aussi, et
//! l'image suivante les montre dès qu'ils arrivent.
//!
//! **Une case a le cadre du projet** : sa largeur est la hauteur du pavé au
//! rapport de la résolution, et une image d'un autre rapport y est rognée
//! au centre plutôt que déformée.
//!
//! **La forme d'onde est à l'échelle du son joué** : le volume du clip et
//! celui de sa piste la grandissent ou la tassent. Sa hauteur est en
//! décibels, de [`FLOOR`] à la pleine échelle, comme Resolve sait la
//! montrer : en amplitude linéaire, une voix posée à −18 dB n'occuperait
//! qu'un huitième du pavé, et ses syllabes ne se distingueraient plus.
//! Chaque colonne de pixels montre le plus bas et le plus haut des seaux
//! qu'elle couvre, voilés, et leur énergie, pleine : une attaque se lit à
//! sa crête, une voix posée à son corps. Les flottants ne servent qu'au dessin.

use egui::{Color32, Pos2, Rect, Stroke, Ui, pos2};
use svarog_timeline::{Timecode, TrackKind};

use super::preview::Strip;
use super::{beats, moves, stacked};
use std::sync::Arc;

use crate::album::Album;
use crate::domain::{Block, Filming, Glance, Peak, Scene, cells};

/// Les seaux d'une forme d'onde par seconde de média.
const PER_SECOND: f64 = 40.0;
/// Le moins et le plus de seaux d'une forme d'onde.
const BUCKETS: (f64, f64) = (64.0, 2_000.0);
/// Le niveau, en décibels sous la pleine échelle, au pied de la forme
/// d'onde.
const FLOOR: f32 = 48.0;
/// La teinte de la forme d'onde.
const WAVE: Color32 = Color32::from_rgb(150, 230, 185);

/// Ce que `block` montre de son média dans `rect`, selon la nature de sa
/// piste.
pub(super) fn show(ui: &Ui, strip: &Strip<'_>, block: &Block, rect: Rect) {
    match strip.lane.kind {
        TrackKind::Video => {
            show_film(ui, strip, block, rect);
            moves::show(ui, strip, block, rect);
            stacked::show(ui, strip, block, rect);
        }
        TrackKind::Audio => show_wave(ui, strip, block, rect),
        TrackKind::Text | TrackKind::Subtitle => {}
    }
}

/// Les images de `block` le long de son pavé `rect`.
fn show_film(ui: &Ui, strip: &Strip<'_>, block: &Block, rect: Rect) {
    let (Some(media), Some(visible)) = (&block.media, strip.canvas.visible) else {
        return;
    };
    let resolution = strip.look.scene.facts().resolution;
    let ratio = f64::from(resolution.width) / f64::from(resolution.height.max(1));
    let width = (f64::from(rect.height()) * ratio).round().max(8.0);
    let filming = Filming {
        view: strip.canvas.view,
        cell: whole(width),
        visible,
    };
    let painter = ui.painter_at(rect.intersect(strip.canvas.area));
    for cell in cells(block, &filming) {
        let glance = Glance::Still {
            media: media.clone(),
            at: cell.at,
        };
        let Some(texture) = strip.look.album.still(ui.ctx(), &glance) else {
            continue;
        };
        let left = strip.canvas.x(cell.span.start());
        #[expect(clippy::cast_possible_truncation, reason = "une largeur d'écran")]
        let frame = Rect::from_min_size(
            pos2(left, rect.top()),
            egui::vec2(width as f32, rect.height()),
        );
        let uv = cropped(texture.size_vec2(), frame.size());
        painter.image(texture.id(), frame.shrink(0.5), uv, Color32::WHITE);
    }
}

/// La part de l'image de taille `image` qui remplit `frame` sans la
/// déformer : rognée au centre, en coordonnées de texture.
fn cropped(image: egui::Vec2, frame: egui::Vec2) -> Rect {
    let (image_ratio, frame_ratio) = (image.x / image.y.max(1.0), frame.x / frame.y.max(1.0));
    if image_ratio > frame_ratio {
        let kept = frame_ratio / image_ratio;
        Rect::from_x_y_ranges((1.0 - kept) / 2.0..=f32::midpoint(1.0, kept), 0.0..=1.0)
    } else {
        let kept = image_ratio / frame_ratio;
        Rect::from_x_y_ranges(0.0..=1.0, (1.0 - kept) / 2.0..=f32::midpoint(1.0, kept))
    }
}

/// La forme d'onde de `block` dans son pavé `rect`.
fn show_wave(ui: &Ui, strip: &Strip<'_>, block: &Block, rect: Rect) {
    let (Some(media), Some(source)) = (&block.media, block.source) else {
        return;
    };
    let Some((peaks, per_bucket)) = waved(ui, (strip.look.scene, strip.look.album), media) else {
        return;
    };
    let gain = block
        .sound
        .map_or(1.0, |sound| f32::from(sound.volume) / 100.0)
        * f32::from(strip.lane.volume)
        / 100.0;
    let reading = Reading {
        peaks: &peaks,
        from: seconds(source.start()),
        per_pixel: seconds(source.duration()) / f64::from(rect.width().max(1.0)),
        per_bucket,
        gain,
    };
    draw_wave(ui, strip, rect, &reading);
    beats::show(ui, strip, block, rect);
}

/// Les pics du média `media` de la scène, et les secondes de média qu'un
/// seau couvre, si l'album les a ; sinon ils sont notés manquants. Les
/// vumètres les lisent aussi (SV-413) : le même coup d'œil, le même cache.
pub(super) fn waved(
    ui: &Ui,
    (scene, album): (&Scene, &Album),
    media: &str,
) -> Option<(Arc<[Peak]>, f64)> {
    let medium = scene
        .facts()
        .media
        .iter()
        .find(|medium| medium.id == media)?;
    let duration = seconds(medium.duration);
    let buckets = whole((duration * PER_SECOND).clamp(BUCKETS.0, BUCKETS.1));
    let glance = Glance::Wave {
        media: media.to_owned(),
        buckets,
    };
    let peaks = album.wave(ui.ctx(), &glance)?;
    Some((peaks, duration / f64::from(buckets.max(1))))
}

/// Comment une colonne du pavé lit les pics de son média.
struct Reading<'a> {
    peaks: &'a [Peak],
    /// Le premier instant joué de la source, en secondes.
    from: f64,
    /// Les secondes de source qu'un pixel couvre.
    per_pixel: f64,
    /// Les secondes de source qu'un seau couvre.
    per_bucket: f64,
    /// Le volume du clip par celui de sa piste.
    gain: f32,
}

/// Une colonne par pixel montré de `rect`, du plus bas au plus haut des
/// seaux qu'elle couvre, à l'échelle du volume de la lecture.
fn draw_wave(ui: &Ui, strip: &Strip<'_>, rect: Rect, reading: &Reading<'_>) {
    let shown = rect.intersect(strip.canvas.area);
    let painter = ui.painter_at(shown);
    let (middle, half) = (rect.center().y, rect.height() / 2.0 - 2.0);
    painter.hline(
        shown.x_range(),
        middle,
        Stroke::new(1.0, WAVE.gamma_multiply(0.35)),
    );
    let first = (shown.left() - rect.left()).floor();
    let columns = shown.width().ceil();
    let mut x = first;
    while x < first + columns {
        if let Some(peak) = column(reading, f64::from(x)) {
            let level = |value: i16| decibels(f32::from(value) / 1_000.0 * reading.gain) * half;
            let at = rect.left() + x + 0.5;
            let span = |high: f32, low: f32| {
                [
                    Pos2::new(at, middle - high.max(0.5)),
                    Pos2::new(at, middle - low.min(-0.5)),
                ]
            };
            let crest = span(level(peak.max), level(peak.min));
            painter.line_segment(crest, Stroke::new(1.0, WAVE.gamma_multiply(0.55)));
            let body = span(level(peak.rms), -level(peak.rms));
            painter.line_segment(body, Stroke::new(1.0, WAVE));
        }
        x += 1.0;
    }
}

/// Le plus bas, le plus haut et la plus forte énergie des seaux que couvre
/// la colonne `x` du pavé.
fn column(reading: &Reading<'_>, x: f64) -> Option<Peak> {
    let start = reading.from + x * reading.per_pixel;
    let end = start + reading.per_pixel;
    let index = |at: f64| (at / reading.per_bucket).floor();
    let (first, last) = (index(start).max(0.0), index(end).max(index(start) + 1.0));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "des rangs positifs"
    )]
    let covered = reading
        .peaks
        .get(first as usize..(last as usize).min(reading.peaks.len()))?;
    let low = covered.iter().map(|peak| peak.min).min()?;
    let high = covered.iter().map(|peak| peak.max).max()?;
    let rms = covered.iter().map(|peak| peak.rms).max()?;
    Some(Peak {
        min: low,
        max: high,
        rms,
    })
}

/// La hauteur d'une amplitude signée, de −1 à 1, en décibels de [`FLOOR`]
/// à la pleine échelle.
fn decibels(amplitude: f32) -> f32 {
    let level = (20.0 * amplitude.abs().max(1e-6).log10() + FLOOR) / FLOOR;
    level.clamp(0.0, 1.0).copysign(amplitude)
}

/// `at` en secondes, pour le dessin seulement.
#[expect(clippy::cast_precision_loss, reason = "une durée affichée")]
pub(super) fn seconds(at: Timecode) -> f64 {
    at.num() as f64 / f64::from(at.den().get())
}

/// Un nombre positif d'affichage arrondi en entier.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "le cast d'un flottant sature : négatif ou NaN donne zéro"
)]
fn whole(value: f64) -> u32 {
    value.round() as u32
}
