//! L'aperçu d'un instant où deux pistes vidéo se superposent (SV-401) :
//! le moniteur passe par le même compilateur que l'export, et montre donc
//! l'image dans l'image.

use std::num::NonZeroU32;
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfprobeProber, Frame, MediaIndex};
use svarog_render::FrameScale;
use svarog_timeline::{
    Blend, Clip, FrameRate, IdGen, Level, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind, Transform,
};

use super::common::run;
use super::lab::{Lab, StdError, TestResult, at, request};

/// Importe deux secondes de `color` en 320 × 240.
fn plain(
    lab: &Lab,
    (index, ids): (&mut MediaIndex, &mut IdGen),
    color: &str,
) -> Result<svarog_timeline::MediaRef, Box<dyn StdError>> {
    let file = lab.dir.join(format!("{color}.mkv"));
    let mut command = Command::new(lab.binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    let source = format!("color=c={color}:size=320x240:rate=25");
    command.args(["-f", "lavfi", "-i", &source]);
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "yuv444p"]);
    command.arg(&file);
    run(command, "média uni")?;
    let prober = FfprobeProber::new(
        lab.binaries.ffprobe().to_path_buf(),
        Duration::from_secs(30),
    );
    let media = index.import(&prober, ids, &file)?;
    Ok(index.media_ref(media).ok_or("média absent")?)
}

/// Le bleu sur V1, et sur V2 le rouge réduit de moitié de 1 s à 2 s.
fn picture_in_picture(lab: &Lab) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let blue = plain(lab, (&mut index, &mut ids), "blue")?;
    let red = plain(lab, (&mut index, &mut ids), "red")?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let below = timeline.add_track(TrackKind::Video, "V1")?;
    let above = timeline.add_track(TrackKind::Video, "V2")?;
    let whole = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &blue, whole, Timecode::ZERO)?;
    timeline.add_clip(below, clip)?;
    let second = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &red, second, Timecode::new(1, 1)?)?;
    clip.transform = Transform {
        scale: svarog_timeline::Animated::Fixed(Level::new(50)?),
        ..Transform::IDENTITY
    };
    timeline.add_clip(above, clip)?;
    Ok((timeline, index))
}

/// Le gris sur V1, et sur V2 le rouge en produit de 1 s à 2 s (SV-521).
fn multiplied(lab: &Lab) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let gray = plain(lab, (&mut index, &mut ids), "gray")?;
    let red = plain(lab, (&mut index, &mut ids), "red")?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let below = timeline.add_track(TrackKind::Video, "V1")?;
    let above = timeline.add_track(TrackKind::Video, "V2")?;
    let whole = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &gray, whole, Timecode::ZERO)?;
    timeline.add_clip(below, clip)?;
    let second = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &red, second, Timecode::new(1, 1)?)?;
    clip.transform.blend = Blend::Multiply;
    timeline.add_clip(above, clip)?;
    Ok((timeline, index))
}

/// Le pixel `(x, y)` d'une trame RGBA, sans son alpha.
fn rgb(frame: &Frame, (x, y): (u32, u32)) -> Result<[u8; 3], Box<dyn StdError>> {
    let start = usize::try_from((y * frame.width + x) * 4)?;
    let pixel = frame.data.get(start..start + 3).ok_or("pixel hors trame")?;
    Ok([pixel[0], pixel[1], pixel[2]])
}

/// Tue : un aperçu compilé sans la piste du dessus, ou qui la monte
/// encore à un instant où elle ne montre rien.
#[test]
fn the_preview_shows_the_upper_track_over_the_lower_one() -> TestResult {
    let Some(lab) = Lab::open("pistes")? else {
        return Ok(());
    };
    let (timeline, index) = picture_in_picture(&lab)?;
    let on = (&timeline, &index);
    let stacked = lab.frame(request(on, at(37)?, FrameScale::Full))?;
    let [r, g, b] = rgb(&stacked, (160, 120))?;
    assert!(
        r > 220 && g < 35 && b < 35,
        "le rouge au centre : {r} {g} {b}"
    );
    let [r, g, b] = rgb(&stacked, (20, 20))?;
    assert!(b > 220 && r < 35 && g < 35, "le bleu autour : {r} {g} {b}");
    let alone = lab.frame(request(on, at(12)?, FrameScale::Full))?;
    let [r, g, b] = rgb(&alone, (160, 120))?;
    assert!(
        b > 220 && r < 35 && g < 35,
        "V1 seule avant 1 s : {r} {g} {b}"
    );
    Ok(())
}

/// Tue : des trames du mode comptées depuis la timeline et non depuis la
/// fenêtre que l'aperçu rend, qui laisseraient le rouge pur au moniteur
/// quand l'export le fond dans le gris.
#[test]
fn the_preview_blends_an_upper_clip_as_the_export_does() -> TestResult {
    let Some(lab) = Lab::open("fusion")? else {
        return Ok(());
    };
    let (timeline, index) = multiplied(&lab)?;
    let on = (&timeline, &index);
    let fused = lab.frame(request(on, at(37)?, FrameScale::Full))?;
    // Le gris 128 multiplié par le rouge pur : la moitié du rouge, ni
    // vert ni bleu.
    let [r, g, b] = rgb(&fused, (160, 120))?;
    assert!(
        (115..=141).contains(&r) && g < 12 && b < 12,
        "gris × rouge : {r} {g} {b}"
    );
    Ok(())
}
