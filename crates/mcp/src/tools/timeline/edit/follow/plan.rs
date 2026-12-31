//! Le cadrage d'un clip qui suit un sujet, trame par trame, puis en
//! images clés.
//!
//! Pour chaque axe, dans cet ordre :
//!
//! 1. le décalage qui pose le centre du sujet au centre de la zone ;
//! 2. lissé (`smooth.rs`), sans dépassement ni retard ;
//! 3. ramené dans la bande où le sujet reste dans la zone : le lissage ne
//!    le fait jamais sortir, il ne fait qu'effacer ce qui tremble dedans ;
//! 4. ramené dans la portée sans bord noir (`geometry.rs`), qui l'emporte
//!    sur la zone : un sujet collé au bord de l'image ne peut pas être
//!    centré sans montrer le noir, et la réponse le dit ;
//! 5. écrit en images clés aussi rares que possible (`keys.rs`).
//!
//! L'échelle est fixe, celle qui couvre le cadre fois `zoom`, ou celle
//! d'un punch-in (`punch.rs`) ; les décalages se calculent sous l'échelle
//! de chaque trame.

use svarog_timeline::{Animated, Clip, FrameRate, Level, Timecode};

use crate::error::ToolError;
use crate::tools::timeline::checks::track::Centers;

use super::super::params::Follow;
use super::geometry::{self, Axis};
use super::keys::{self, Wanted};
use super::punch::{self, Window};
use super::{path, refused, untracked};

/// Ce qui borne `x` et `y` dans le domaine.
const REACH: i32 = 16_384;

/// L'écart à la zone qu'un cadrage tolère sans le signaler : l'arrondi
/// d'un pixel et la ligne droite entre deux images clés.
const SLACK: f64 = 0.005;

/// Le clip et ce qui le pose dans le cadre.
pub(super) struct Shot<'a> {
    /// Le clip suivi.
    pub(super) clip: &'a Clip,
    /// Le cadre de la timeline, en pixels.
    pub(super) frame: (u32, u32),
    /// La cadence de la timeline.
    pub(super) rate: FrameRate,
    /// L'image du média, en pixels.
    pub(super) media: (u32, u32),
}

/// Le cadrage calculé.
pub(super) struct Framing {
    /// Le décalage horizontal.
    pub(super) x: Animated<{ -REACH }, REACH>,
    /// Le décalage vertical.
    pub(super) y: Animated<{ -REACH }, REACH>,
    /// L'échelle.
    pub(super) scale: Animated<1, 1000>,
    /// L'instant de chaque trame du clip, depuis son début.
    pub(super) offsets: Vec<Timecode>,
    /// Le rang des trames où le centre du sujet sort de la zone.
    pub(super) outside: Vec<usize>,
}

/// Un axe du cadrage : l'échelle et le sujet de chaque trame, et la zone.
struct Lane<'a> {
    axis: Axis,
    scales: &'a [f64],
    subjects: Vec<f64>,
    zone: (f64, f64),
}

/// Le cadrage de `shot` qui suit `centers` comme `follow` le demande ; la
/// réplique `cue` du punch-in, en temps du clip, s'il y en a un.
///
/// # Errors
///
/// `no_tracked_subject` si aucune image que le clip montre n'a le sujet ;
/// `invalid_params` si l'échelle passe 1000 centièmes ; ceux du punch-in.
pub(super) fn plan(
    shot: &Shot<'_>,
    follow: &Follow,
    centers: &Centers,
    cue: Option<(Timecode, Timecode)>,
) -> Result<Framing, ToolError> {
    let offsets = path::offsets(shot.clip, shot.rate)?;
    let subjects = path::sampled(centers, shot.clip, &offsets, follow.id.as_deref())?;
    let subjects = subjects.ok_or_else(|| untracked(follow.id.as_deref()))?;
    let axes = geometry::axes(shot.frame, shot.media);
    let scale = scaling(shot, follow, geometry::covering(axes, follow.zoom), cue)?;
    let scales = offsets
        .iter()
        .map(|offset| Ok(f64::from(scale.at(*offset)?.value())))
        .collect::<Result<Vec<_>, svarog_timeline::Error>>()?;
    let sigma = sigma(follow.smoothing, shot.rate)?;
    let [left, top, right, bottom] = follow.zone;
    let lanes = [(0, (left, right)), (1, (top, bottom))].map(|(rank, zone)| Lane {
        axis: axes[rank],
        scales: &scales,
        subjects: subjects.iter().map(|spot| spot[rank]).collect(),
        zone,
    });
    let x = keys::keyed(&wanted(&lanes[0], sigma), &offsets)?;
    let y = keys::keyed(&wanted(&lanes[1], sigma), &offsets)?;
    let outside = outside(&lanes, (&x, &y), &offsets)?;
    Ok(Framing {
        x,
        y,
        scale,
        offsets,
        outside,
    })
}

/// L'échelle du clip : fixe à `base` centièmes, ou celle du punch-in.
fn scaling(
    shot: &Shot<'_>,
    follow: &Follow,
    base: f64,
    cue: Option<(Timecode, Timecode)>,
) -> Result<Animated<1, 1000>, ToolError> {
    let too_big = || {
        refused(
            "transform.follow.zoom",
            "l'échelle passerait 1000 centièmes",
        )
    };
    let bounded = |value: f64| (value <= 1000.0).then(|| whole(value)).ok_or_else(too_big);
    let (Some(punch), Some((start, end))) = (&follow.punch_in, cue) else {
        let level = Level::new(bounded(base)?).map_err(|_| too_big())?;
        return Ok(Animated::Fixed(level));
    };
    let peak = (base * f64::from(punch.zoom) / 100.0 - 1e-9).ceil();
    let frame = Timecode::from_frames(1, shot.rate)?;
    let window = Window {
        start,
        end,
        ease: punch.ease,
        frame,
    };
    punch::scale(bounded(base)?, bounded(peak)?, window)
}

/// L'écart type du lissage, en trames de la timeline.
fn sigma(smoothing: Timecode, rate: FrameRate) -> Result<f64, ToolError> {
    let frames = smoothing.frame_containing(rate)?;
    Ok(f64::from(i32::try_from(frames).unwrap_or(i32::MAX)))
}

/// La valeur voulue de chaque trame de `lane`, et sa portée.
fn wanted(lane: &Lane<'_>, sigma: f64) -> Vec<Wanted> {
    let Lane { axis, scales, .. } = *lane;
    let middle = f64::midpoint(lane.zone.0, lane.zone.1);
    let aimed: Vec<f64> = scales
        .iter()
        .zip(&lane.subjects)
        .map(|(scale, subject)| axis.offset(*scale, *subject, middle))
        .collect();
    let smoothed = super::smooth::gaussian(&aimed, sigma);
    scales
        .iter()
        .zip(&lane.subjects)
        .zip(smoothed)
        .map(|((scale, subject), value)| {
            let low_band = axis.offset(*scale, *subject, lane.zone.0);
            let high_band = axis.offset(*scale, *subject, lane.zone.1);
            let reach = axis.reach(*scale);
            let value = value.clamp(low_band, high_band).clamp(-reach, reach);
            let (low, high) = (whole(-reach).max(-REACH), whole(reach).min(REACH));
            Wanted {
                value: whole(value).clamp(low, high),
                low,
                high,
            }
        })
        .collect()
}

/// Le rang des trames où le centre du sujet, cadré par `x` et `y`, sort
/// de la zone de plus de [`SLACK`].
fn outside(
    lanes: &[Lane<'_>; 2],
    placed: (&Animated<{ -REACH }, REACH>, &Animated<{ -REACH }, REACH>),
    offsets: &[Timecode],
) -> Result<Vec<usize>, ToolError> {
    let mut outside = Vec::new();
    for (rank, offset) in offsets.iter().enumerate() {
        let shifts = [placed.0.at(*offset)?, placed.1.at(*offset)?];
        let strays = lanes.iter().zip(shifts).any(|(lane, shift)| {
            let scale = lane.scales[rank];
            let landing = lane
                .axis
                .landing(scale, lane.subjects[rank], f64::from(shift.value()));
            landing < lane.zone.0 - SLACK || landing > lane.zone.1 + SLACK
        });
        if strays {
            outside.push(rank);
        }
    }
    Ok(outside)
}

/// `value` à l'entier le plus proche, dans l'étendue d'un réglage.
fn whole(value: f64) -> i32 {
    // Borné juste avant : la conversion est exacte.
    #[expect(clippy::cast_possible_truncation, reason = "borné à ±32 768")]
    let whole = value.round().clamp(-32_768.0, 32_768.0) as i32;
    whole
}
