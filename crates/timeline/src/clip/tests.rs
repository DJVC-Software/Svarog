//! La construction bornée par le média, la forme écrite, et l'intervalle
//! sur la piste : exact à toute vitesse, débordement nommé sinon.

use proptest::prelude::*;

use crate::error::Operation;
use crate::ids::IdGen;

use super::*;

type TestResult = Result<(), Error>;

/// Média muet de `seconds` secondes.
fn media(ids: &mut IdGen, seconds: i64) -> Result<MediaRef, Error> {
    Ok(MediaRef {
        id: ids.fresh()?,
        duration: Timecode::new(seconds, 1)?,
        has_video: true,
        audio_channels: 0,
        frame_rate: None,
    })
}

fn range(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
    TimeRange::new(
        Timecode::new(start.0, start.1)?,
        Timecode::new(duration.0, duration.1)?,
    )
}

/// Clip de `source` dans un média de six secondes, posé à zéro.
fn clip(source: TimeRange) -> Result<Clip, Error> {
    let mut ids = IdGen::new();
    let media = media(&mut ids, 6)?;
    Clip::new(ids.fresh()?, &media, source, Timecode::new(0, 1)?)
}

#[test]
fn new_gives_an_enabled_clip_at_normal_speed_on_the_media() -> TestResult {
    let mut ids = IdGen::new();
    let media = media(&mut ids, 6)?;
    let source = range((1, 1), (2, 1))?;
    let clip = Clip::new(ids.fresh()?, &media, source, Timecode::new(3, 1)?)?;
    assert_eq!((clip.media, clip.source), (media.id, source));
    assert_eq!(clip.position, Timecode::new(3, 1)?);
    assert_eq!(clip.speed, Ratio::new(1, 1)?);
    assert!(clip.enabled);
    Ok(())
}

#[test]
fn json_names_every_field_and_round_trips() -> Result<(), Box<dyn std::error::Error>> {
    let mut clip = clip(range((1, 2), (3, 1))?)?;
    clip.speed = Ratio::new(3, 2)?;
    clip.enabled = false;
    let json = serde_json::to_string(&clip)?;
    assert_eq!(
        json,
        concat!(
            r#"{"id":1,"media":0,"source":{"start":"1/2","duration":"3/1"},"#,
            r#""position":"0/1","speed":"3/2","enabled":false}"#
        )
    );
    assert_eq!(serde_json::from_str::<Clip>(&json)?, clip);
    let refused =
        serde_json::from_str::<Clip>(&json.replace("\"enabled\"", "\"end\":\"7/2\",\"enabled\""));
    assert!(
        refused.is_err_and(|error| error.to_string().starts_with("unknown field `end`")),
        "l'intervalle sur la piste se recalcule, il ne s'écrit pas"
    );
    Ok(())
}

#[test]
fn a_clip_without_sound_settings_reads_at_unity_without_fades_and_writes_none()
-> Result<(), Box<dyn std::error::Error>> {
    let json = concat!(
        r#"{"id":1,"media":0,"source":{"start":"0/1","duration":"3/1"},"#,
        r#""position":"0/1","speed":"1/1","enabled":true}"#
    );
    let read = serde_json::from_str::<Clip>(json)?;
    assert_eq!(read.volume.percent(), 100);
    assert_eq!((read.fade_in.num(), read.fade_out.num()), (0, 0));
    assert!(read.transform.is_identity(), "neutre, comme avant SV-396");
    assert!(read.color.is_neutral(), "neutre, comme avant SV-397");
    assert_eq!(serde_json::to_string(&read)?, json);
    Ok(())
}

#[test]
fn a_clip_volume_and_fades_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let mut clip = clip(range((0, 1), (3, 1))?)?;
    clip.volume = Volume::new(35)?;
    clip.fade_in = Timecode::new(1, 2)?;
    clip.fade_out = Timecode::new(1, 1)?;
    let json = serde_json::to_string(&clip)?;
    assert!(
        json.ends_with(r#""volume":35,"fade_in":"1/2","fade_out":"1/1"}"#),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<Clip>(&json)?, clip);
    Ok(())
}

#[test]
fn a_clip_transform_is_written_whole_and_round_trips() -> Result<(), Box<dyn std::error::Error>> {
    let mut clip = clip(range((0, 1), (3, 1))?)?;
    clip.transform.x = crate::Animated::Fixed(crate::Level::new(-120)?);
    clip.transform.crop_left = crate::Animated::Fixed(crate::Level::new(10)?);
    let json = serde_json::to_string(&clip)?;
    let written = concat!(
        r#""transform":{"x":-120,"y":0,"scale":100,"rotation":0,"opacity":100,"#,
        r#""crop_top":0,"crop_bottom":0,"crop_left":10,"crop_right":0}}"#
    );
    assert!(json.ends_with(written), "{json}");
    assert_eq!(serde_json::from_str::<Clip>(&json)?, clip);
    Ok(())
}

#[test]
fn a_clip_color_is_written_whole_and_round_trips() -> Result<(), Box<dyn std::error::Error>> {
    let mut clip = clip(range((0, 1), (3, 1))?)?;
    clip.color.brightness = crate::Level::new(-20)?;
    clip.color.temperature = crate::Level::new(4000)?;
    let json = serde_json::to_string(&clip)?;
    let written = concat!(
        r#""color":{"brightness":-20,"contrast":100,"saturation":100,"gamma":100,"#,
        r#""temperature":4000}}"#
    );
    assert!(json.ends_with(written), "{json}");
    assert_eq!(serde_json::from_str::<Clip>(&json)?, clip);
    Ok(())
}

#[test]
fn new_accepts_a_source_that_fills_the_media_exactly() -> TestResult {
    assert!(clip(range((0, 1), (6, 1))?).is_ok());
    assert!(clip(range((11, 2), (1, 2))?).is_ok(), "finit sur la durée");
    Ok(())
}

#[test]
fn new_refuses_a_source_that_ends_after_the_media() -> TestResult {
    let mut ids = IdGen::new();
    let media = media(&mut ids, 6)?;
    let id: ClipId = ids.fresh()?;
    let refused = Clip::new(id, &media, range((5, 1), (2, 1))?, Timecode::new(0, 1)?);
    assert_eq!(
        refused,
        Err(Error::SourceExhausted {
            clip: id,
            media: media.id,
        })
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("clip ClipId(1) : la source sort du média MediaId(0)".to_owned())
    );
    Ok(())
}

#[test]
fn new_refuses_a_source_that_starts_before_zero() -> TestResult {
    assert!(matches!(
        clip(range((-1, 48_000), (1, 1))?),
        Err(Error::SourceExhausted { .. })
    ));
    Ok(())
}

#[test]
fn timeline_range_starts_at_the_position_and_lasts_the_source() -> TestResult {
    let mut clip = clip(range((3, 1), (1, 30))?)?;
    clip.position = Timecode::new(1, 48_000)?;
    assert_eq!(clip.timeline_range()?, range((1, 48_000), (1, 30))?);
    Ok(())
}

#[test]
fn double_speed_halves_the_timeline_duration_exactly() -> TestResult {
    let mut clip = clip(range((0, 1), (1_001, 30_000))?)?;
    clip.speed = Ratio::new(2, 1)?;
    assert_eq!(
        clip.timeline_range()?.duration(),
        Timecode::new(1_001, 60_000)?
    );
    assert_eq!(clip.timeline_range()?.end(), Timecode::new(1_001, 60_000)?);
    Ok(())
}

#[test]
fn a_slower_speed_stretches_the_timeline_duration() -> TestResult {
    let mut clip = clip(range((0, 1), (1, 1))?)?;
    clip.speed = Ratio::new(2, 3)?;
    assert_eq!(clip.timeline_range()?.duration(), Timecode::new(3, 2)?);
    Ok(())
}

#[test]
fn a_range_whose_end_leaves_the_type_is_an_overflow() -> TestResult {
    let widest = Timecode::new(i64::MAX, 1)?;
    let one = Timecode::new(1, 1)?;
    let mut clip = clip(range((0, 1), (1, 1))?)?;
    clip.position = widest;
    assert_eq!(
        clip.timeline_range(),
        Err(Error::Overflow {
            operation: Operation::Add(widest, one),
        })
    );
    Ok(())
}

#[test]
fn a_duration_whose_base_leaves_the_type_at_this_speed_is_an_overflow() -> TestResult {
    // 2^16 et 2^16 + 1 sont premiers entre eux : la base du quotient
    // dépasse u32.
    let mut clip = clip(range((0, 1), (1, 65_536))?)?;
    clip.speed = Ratio::new(65_537, 1)?;
    assert_eq!(
        clip.timeline_range(),
        Err(Error::Overflow {
            operation: Operation::Div(Timecode::new(1, 65_536)?, clip.speed),
        })
    );
    Ok(())
}

// Source à base ≤ 2^16 et numérateurs dans i32, vitesse à termes ≤ 2^16.
// Le quotient a une base ≤ (2^16 − 1)², sous u32, et un numérateur sous
// 2^47 ; la position, entière dans i16, laisse la borne de fin dans i64.
// Aucun débordement possible, donc chaque échec est une faute
// d'arithmétique.
fn any_clip() -> impl Strategy<Value = Clip> {
    let source = (1..=u32::from(u16::MAX), 0..=i32::MAX, 1..=i32::MAX);
    let speed = (1..=i64::from(u16::MAX), 1..=u32::from(u16::MAX));
    (source, speed, any::<i16>()).prop_filter_map(
        "clip hors bornes",
        |((den, start, duration), (speed_num, speed_den), position)| {
            let start = Timecode::new(i64::from(start), den).ok()?;
            let duration = Timecode::new(i64::from(duration), den).ok()?;
            let source = TimeRange::new(start, duration).ok()?;
            let mut ids = IdGen::new();
            let media = MediaRef {
                id: ids.fresh().ok()?,
                duration: source.end(),
                has_video: true,
                audio_channels: 0,
                frame_rate: None,
            };
            let position = Timecode::new(i64::from(position), 1).ok()?;
            let mut clip = Clip::new(ids.fresh().ok()?, &media, source, position).ok()?;
            clip.speed = Ratio::new(speed_num, speed_den).ok()?;
            Some(clip)
        },
    )
}

proptest! {
    #[test]
    fn timeline_duration_times_speed_is_the_source_duration(clip in any_clip()) {
        let range = clip.timeline_range()?;
        prop_assert_eq!(range.start(), clip.position);
        let (played, source, speed) = (range.duration(), clip.source.duration(), clip.speed);
        // Produits en croix : played × speed == source, sans passer par
        // l'arithmétique sous test.
        let left = i128::from(played.num()) * i128::from(speed.num())
            * i128::from(source.den().get());
        let right = i128::from(source.num()) * i128::from(played.den().get())
            * i128::from(speed.den().get());
        prop_assert_eq!(left, right);
    }
}
