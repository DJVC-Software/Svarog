# Exemple

Une interview de 90 s, un plan de coupe de 30 s ; dix secondes de
l'interview sur une piste vidéo, trois secondes de plan de coupe
insérées au milieu, une scission, un fondu sur une coupe, et ce que le
rendu en lit.

```
use std::num::NonZeroU32;

use svarog_timeline::{
    Clip, Error, FrameRate, Insertion, MediaCatalog, MediaRef, Segment, TimeRange, Timecode,
    Timeline, TimelineSettings, TrackKind, Transition, TransitionKind,
};

# fn main() -> Result<(), Error> {
// 1080p à 25 i/s sur une base de 48 kHz.
let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
let mut timeline = Timeline::new(settings);

// Les médias, tels que l'adaptateur les aurait sondés ; leurs
// identifiants viennent du générateur de la timeline.
let interview = MediaRef {
    id: timeline.fresh()?,
    duration: Timecode::new(90, 1)?,
    has_video: true,
    audio_channels: 2,
    frame_rate: Some(FrameRate::FPS_25),
};
let cutaway = MediaRef {
    id: timeline.fresh()?,
    duration: Timecode::new(30, 1)?,
    has_video: true,
    audio_channels: 0,
    frame_rate: Some(FrameRate::FPS_25),
};
let catalog: MediaCatalog = [interview, cutaway].into_iter().collect();

// Les dix premières secondes de l'interview, posées à zéro.
let video = timeline.add_track(TrackKind::Video, "V1")?;
let zero = Timecode::new(0, 1)?;
let ten_seconds = TimeRange::new(zero, Timecode::new(10, 1)?)?;
let talk = Clip::new(timeline.fresh()?, &interview, ten_seconds, zero)?;
timeline.add_clip(video, talk)?;

// Trois secondes de plan de coupe insérées à 4 s : l'interview est
// scindée, et sa seconde moitié recule de trois secondes.
let three_seconds = TimeRange::new(zero, Timecode::new(3, 1)?)?;
let b_roll = Clip::new(timeline.fresh()?, &cutaway, three_seconds, zero)?;
let insertion = Insertion {
    track: video,
    at: Timecode::new(4, 1)?,
    ripple_all_tracks: false,
};
timeline.insert(b_roll.clone(), insertion)?;
assert_eq!(timeline.duration(), Timecode::new(13, 1)?);

// Scinder le plan de coupe en 5 s : la moitié gauche garde son
// identifiant, la droite en reçoit un neuf, et les deux sources se
// recomposent exactement.
let (left, right) = timeline.split(video, Timecode::new(5, 1)?)?;
assert_eq!(left, b_roll.id);
assert_ne!(right, b_roll.id);

// Un fondu enchaîné sur la coupe en 7 s, entre le plan de coupe et la
// fin de l'interview.
let cut = Timecode::new(7, 1)?;
let fade = Transition {
    kind: TransitionKind::CrossFade,
    duration: Timecode::new(1, 2)?,
};
timeline
    .track_mut(video)
    .ok_or(Error::UnknownTrack { track: video })?
    .set_transition(cut, fade)?;

// Ce que le rendu lit : quatre segments, [0, 4), [4, 5), [5, 7) et
// [7, 13), sur chacun desquels l'ensemble des clips actifs ne change pas.
let segments: Vec<Segment> = timeline.segments()?;
assert_eq!(segments.len(), 4);
assert_eq!(segments[3].range.start(), cut);

// Rien à reprocher, la source de chaque clip dans son média comprise.
assert!(timeline.validate_with(&catalog).is_empty());
# Ok(())
# }
```
