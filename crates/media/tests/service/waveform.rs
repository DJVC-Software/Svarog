//! La forme d'onde d'un média par le service (SV-395) : écrite par le
//! vrai ffmpeg sous le cache, puis relue de lui sans processus.

use std::fs;
use std::num::NonZeroUsize;

use svarog_media::{Error, Sampling};

use crate::{TestResult, bench};

fn sampling(buckets: usize) -> Result<Sampling, &'static str> {
    Ok(Sampling {
        range: None,
        buckets: NonZeroUsize::new(buckets).ok_or("zéro seau")?,
    })
}

/// La seconde lecture ne lance rien : la source effacée entre les deux,
/// un processus ne la trouverait plus.
#[test]
fn a_waveform_once_written_is_read_back_from_the_cache() -> TestResult {
    let Some(mut bench) = bench("waveform-cache")? else {
        return Ok(());
    };
    let copy = bench.copy("sine-440-10s.wav", "sinus.wav")?;
    let id = bench.service.import(&mut bench.ids, &copy)?.id;
    let written = bench.service.waveform(id, sampling(50)?)?;
    assert_eq!(written.len(), 50);
    // Un sinus de `sine` : une amplitude d'un huitième de la pleine échelle.
    assert!(written.iter().all(|peak| peak.max > 0.1 && peak.min < -0.1));
    fs::remove_file(&copy)?;
    assert_eq!(bench.service.waveform(id, sampling(50)?)?, written);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_media_without_sound_has_no_waveform() -> TestResult {
    let Some(mut bench) = bench("waveform-mute")? else {
        return Ok(());
    };
    let id = bench.import("testsrc-720p-noaudio-5s.mp4")?.id;
    let refused = bench.service.waveform(id, sampling(10)?);
    assert!(
        matches!(refused, Err(Error::Unsupported { .. })),
        "{refused:?}"
    );
    bench.cleanup()?;
    Ok(())
}
