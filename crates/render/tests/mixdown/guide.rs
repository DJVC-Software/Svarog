//! La piste guide (SV-485) : la musique du montage de `mixdown.rs`,
//! marquée guide, n'entre ni au rendu, ni dans une piste séparée, ni à la
//! mesure du master ; seul le son d'une lecture la garde.

use super::*;

/// Le montage du banc `test`, sa musique marquée guide ; `None` sans
/// ffmpeg.
fn guided(test: &str) -> Built<Option<Bench>> {
    let Some(mut bench) = bench(test)? else {
        return Ok(None);
    };
    let music = bench.timeline.track_mut(bench.music).ok_or("musique")?;
    music.guide = true;
    Ok(Some(bench))
}

#[test]
fn a_guide_track_is_absent_from_a_render_and_heard_in_an_audition() -> TestResult {
    let Some(bench) = guided("guide-rendu")? else {
        return Ok(());
    };
    let export = bench.export(
        ("export.mov", OutputPreset::ProResProxy),
        None,
        Mixdown::default(),
    )?;
    let audition = Mixdown {
        audition: true,
        ..Mixdown::default()
    };
    let heard = bench.export(("lecture.mov", OutputPreset::ProResProxy), None, audition)?;
    let (export, heard) = (bench.samples(&export)?, bench.samples(&heard)?);
    let guide = decibels(energy(&export, MUSIC.1) / energy(&heard, MUSIC.1));
    let voice = decibels(energy(&export, VOICE.1) / energy(&heard, VOICE.1));
    eprintln!("guide : {guide:.1} dB à l'export face à la lecture, voix {voice:+.2} dB");
    assert!(guide < -60.0, "le guide part à l'export : {guide:.1} dB");
    assert!(voice.abs() < 0.1, "la voix a changé : {voice:+.2} dB");
    std::fs::remove_dir_all(&bench.dir)?;
    Ok(())
}

#[test]
fn a_guide_track_stays_out_of_the_stems_and_of_the_master_measure() -> TestResult {
    let Some(mut bench) = guided("guide-master")? else {
        return Ok(());
    };
    bench
        .timeline
        .set_master(Master::new(Some(-140), Some(-10))?);
    let stems = [(bench.voice, "voix"), (bench.music, "guide")].map(|(track, name)| Stem {
        track,
        path: bench.dir.join(format!("mix.stem.{name}.wav")),
    });
    let mixdown = Mixdown {
        stems: stems.to_vec(),
        ..Mixdown::default()
    };
    let out = bench.export(("mix.mp4", OutputPreset::YouTube1080p), None, mixdown)?;
    let (voice, guide) = (
        bench.samples(&stems[0].path)?,
        bench.samples(&stems[1].path)?,
    );
    let left = decibels(energy(&guide, MUSIC.1) / energy(&voice, VOICE.1));
    let meter = FfmpegLoudnessMeter::new(
        bench.binaries.ffmpeg().to_path_buf(),
        Duration::from_secs(60),
    );
    let levels = meter.measure_mix(&out)?;
    eprintln!(
        "guide : piste séparée à {left:.1} dB de la voix, master à {} LUFS (dixièmes)",
        levels.integrated
    );
    assert!(
        left < -60.0,
        "la piste séparée du guide sonne : {left:.1} dB"
    );
    assert!(
        (levels.integrated + 140).abs() <= 5,
        "le master a mesuré le guide : {}",
        levels.integrated
    );
    std::fs::remove_dir_all(&bench.dir)?;
    Ok(())
}
