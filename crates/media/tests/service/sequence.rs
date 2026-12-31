//! Une suite d'images importée comme une vidéo (SV-433), par le vrai
//! ffmpeg : sa durée et sa cadence, son proxy et sa vignette, une image
//! manquante refusée par son numéro, une copie qui garde son
//! identifiant, une trame qui est l'image du disque, et la mesure d'un
//! import de 500 images. Les images sont écrites par `ffmpeg -f lavfi`
//! dans le dossier du test.

use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Instant;

use svarog_media::{Error, FrameSize, ImageSequence, Stream};
use svarog_timeline::{FrameRate, Timecode};

use crate::{Bench, Setup, TestResult, bench, bench_with, probe};

/// `count` images `testsrc` de `size` en `dir/00001.png…`, à la façon
/// d'un rendu Blender.
fn render_frames(dir: &Path, size: &str, count: u32) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dir)?;
    let source = format!("testsrc=s={size}:r=24");
    let status = process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", &source])
        .args(["-frames:v", &count.to_string()])
        .arg(dir.join("%05d.png"))
        .status()?;
    if !status.success() {
        return Err("les images ne s'écrivent pas".into());
    }
    Ok(())
}

/// Quarante-huit images de 72 × 768 — plus de 720 lignes : un proxy.
fn frames_of(bench: &Bench, name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir = bench.root.join(name);
    render_frames(&dir, "72x768", 48)?;
    Ok(dir)
}

/// Tue : une durée lue à 25 i/s, une suite prise pour une image fixe,
/// un proxy ou une vignette que ffmpeg n'ouvre pas sans cadence.
#[test]
fn a_frame_folder_imports_as_a_video_of_its_images_at_the_given_rate() -> TestResult {
    let Some(mut bench) = bench("sequence-import")? else {
        return Ok(());
    };
    let dir = frames_of(&bench, "frames")?;
    let report = bench
        .service
        .import_sequence(&mut bench.ids, &dir, FrameRate::FPS_24)?;
    let entry = bench.service.info(report.id)?.clone();
    assert_eq!(entry.path, dir.join("%05d.png"));
    assert_eq!(entry.info.duration, Timecode::new(2, 1)?);
    let sequence = ImageSequence {
        first: 1,
        frames: 48,
        rate: FrameRate::FPS_24,
    };
    assert_eq!(entry.info.sequence, Some(sequence));
    assert!(!entry.info.is_still());
    assert!(matches!(
        entry.info.streams.first(),
        Some(Stream::Video { width: 72, height: 768, frame_rate, .. }) if *frame_rate == FrameRate::FPS_24
    ));
    assert!(report.proxy_scheduled);
    let proxy = entry.proxy.ok_or("proxy demandé mais absent")?;
    assert_eq!(probe(&proxy)?, "h264,50,540");
    assert_eq!(bench.thumbnails_of(report.id)?, 1);
    let pattern = bench
        .service
        .import_sequence(&mut bench.ids, &entry.path, FrameRate::FPS_24)?;
    assert_eq!(pattern.id, report.id, "le dossier et son motif : un média");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_missing_image_in_the_middle_is_refused_with_its_number() -> TestResult {
    let Some(mut bench) = bench("sequence-gap")? else {
        return Ok(());
    };
    let dir = frames_of(&bench, "frames")?;
    fs::remove_file(dir.join("00017.png"))?;
    match bench
        .service
        .import_sequence(&mut bench.ids, &dir, FrameRate::FPS_24)
    {
        Err(Error::Import { source, .. }) => {
            assert!(
                matches!(*source, Error::SequenceGap { missing: 17, .. }),
                "{source:?}"
            );
        }
        other => return Err(format!("attendu SequenceGap, obtenu {other:?}").into()),
    }
    assert_eq!(bench.service.list().len(), 0);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_copy_of_the_sequence_elsewhere_keeps_its_identifier_and_relinks() -> TestResult {
    let Some(mut bench) = bench("sequence-copy")? else {
        return Ok(());
    };
    let dir = frames_of(&bench, "frames")?;
    let first = bench
        .service
        .import_sequence(&mut bench.ids, &dir, FrameRate::FPS_24)?;
    let copy = bench.root.join("ailleurs");
    fs::create_dir_all(&copy)?;
    for image in fs::read_dir(&dir)? {
        let image = image?;
        fs::copy(image.path(), copy.join(image.file_name()))?;
    }
    let again = bench
        .service
        .import_sequence(&mut bench.ids, &copy, FrameRate::FPS_24)?;
    assert_eq!(again.id, first.id);
    fs::remove_dir_all(&copy)?;
    bench.service.relink(first.id, &dir)?;
    let entry = bench.service.info(first.id)?;
    assert_eq!(entry.path, dir.join("%05d.png"));
    assert!(entry.is_on_disk());
    bench.cleanup()?;
    Ok(())
}

/// L'aperçu natif d'un instant est l'image du disque qui le couvre,
/// pixel pour pixel : la quarante et unième à 40/24 s — à 25 i/s, ce
/// serait la suivante.
#[test]
fn a_native_frame_of_the_sequence_is_the_image_on_disk() -> TestResult {
    let Some(mut bench) = bench("sequence-frame")? else {
        return Ok(());
    };
    let dir = frames_of(&bench, "frames")?;
    let report = bench
        .service
        .import_sequence(&mut bench.ids, &dir, FrameRate::FPS_24)?;
    let still = bench
        .service
        .import(&mut bench.ids, &dir.join("00041.png"))?;
    let t = Timecode::new(40, 24)?;
    let read = bench.service.frame_at(report.id, t, FrameSize::Native)?;
    let image = bench
        .service
        .frame_at(still.id, Timecode::new(0, 1)?, FrameSize::Native)?;
    assert_eq!((read.width, read.height), (72, 768));
    assert!(read.data == image.data, "la trame n'est pas l'image 00041");
    bench.cleanup()?;
    Ok(())
}

/// Le budget de l'empreinte : compter, sonder et identifier 500 images
/// — vingt secondes d'un rendu à 24 i/s — sans toutes les lire.
#[test]
fn importing_five_hundred_images_stays_under_a_second_and_a_half() -> TestResult {
    let setup = Setup {
        thumbnails: false,
        ..Setup::default()
    };
    let Some(mut bench) = bench_with("sequence-500", setup)? else {
        return Ok(());
    };
    let dir = bench.root.join("frames");
    render_frames(&dir, "108x192", 500)?;
    let started = Instant::now();
    let report = bench
        .service
        .import_sequence(&mut bench.ids, &dir, FrameRate::FPS_24)?;
    let elapsed = started.elapsed();
    assert_eq!(report.info.duration, Timecode::new(500, 24)?);
    assert!(elapsed.as_millis() < 1_500, "{elapsed:?}");
    bench.cleanup()?;
    Ok(())
}
