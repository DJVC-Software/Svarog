//! Le rythme d'un média par le service (SV-432) : analysé par le vrai
//! ffmpeg sous le cache, puis relu de lui sans processus.

use std::fs;

use svarog_media::Error;

use crate::{TestResult, bench};

/// La seconde lecture ne lance rien : la source effacée entre les deux,
/// un processus ne la trouverait plus.
#[test]
fn beats_once_analyzed_are_read_back_from_the_cache() -> TestResult {
    let Some(mut bench) = bench("beats-cache")? else {
        return Ok(());
    };
    let copy = bench.copy("sine-440-10s.wav", "sinus.wav")?;
    let id = bench.service.import(&mut bench.ids, &copy)?.id;
    let written = bench.service.beats(id)?;
    // Un sinus tenu n'a pas de tempo : son enveloppe ne revient pas.
    assert_eq!(written.period, None, "{written:?}");
    fs::remove_file(&copy)?;
    assert_eq!(bench.service.beats(id)?, written);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_media_without_sound_has_no_beats() -> TestResult {
    let Some(mut bench) = bench("beats-mute")? else {
        return Ok(());
    };
    let id = bench.import("testsrc-720p-noaudio-5s.mp4")?.id;
    let refused = bench.service.beats(id);
    assert!(
        matches!(refused, Err(Error::Unsupported { .. })),
        "{refused:?}"
    );
    bench.cleanup()?;
    Ok(())
}
