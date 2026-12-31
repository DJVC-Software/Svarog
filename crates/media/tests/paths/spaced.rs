//! Sur les trois systèmes : la copie sous `dossier avec espaces/vidéo —
//! été ü.mp4` se sonde, s'importe sous son chemin tel quel avec un proxy
//! dans le cache, se décode depuis la source et depuis le proxy, et sa
//! forme d'onde se lit puis s'écrit dans le cache.

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

use svarog_media::{
    AudioSource, CacheCategory, CacheKey, DiskCache, FfmpegWaveformExtractor, FfprobeProber,
    FrameSize, Peak, Prober, Stream, read_peaks, write_peaks,
};
use svarog_timeline::Timecode;

use crate::{Bench, CAP, TestResult, has_a_picture, probe_video, within_a_frame};

/// Valeur efficace du sinus de lavfi, amplitude 1/8 : 1/(8√2). Mesurée
/// et justifiée en tête de `waveform.rs`.
const RMS: f32 = 0.088_388_35;

/// Chaque seau a l'efficace du sinus à 1 % près. L'AAC déborde sur les
/// crêtes du premier seau ; l'efficace ne bouge pas (mesuré en tête de
/// `waveform.rs`).
fn assert_sine_rms(peaks: &[Peak]) {
    for (index, peak) in peaks.iter().enumerate() {
        assert!(
            (peak.rms - RMS).abs() <= RMS * 0.01,
            "seau {index} : {peak:?}, attendu efficace {RMS} à 1 % près"
        );
    }
}

#[test]
fn the_probe_reads_the_copy_under_spaces_and_non_ascii() -> TestResult {
    let Some(bench) = Bench::new("probe")? else {
        return Ok(());
    };
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let info = prober.probe(&bench.source)?;
    assert!(info.container.contains("mp4"), "{}", info.container);
    assert!(
        within_a_frame(info.duration, 10)?,
        "durée {:?}, attendu 10 s à une trame près",
        info.duration
    );
    assert_eq!(info.streams.len(), 2, "{:?}", info.streams);
    let Stream::Video { width, height, .. } = &info.streams[0] else {
        return Err(format!("attendu un flux vidéo, obtenu {:?}", info.streams[0]).into());
    };
    assert_eq!((*width, *height), (1920, 1080));
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_import_keeps_the_path_as_given_and_writes_the_proxy_in_the_cache() -> TestResult {
    let Some(mut bench) = Bench::new("import")? else {
        return Ok(());
    };
    let source = bench.source.clone();
    let report = bench.import(&source)?;
    assert!(report.proxy_scheduled, "1 080 lignes : plus de 720");
    let entry = bench.service.info(report.id)?;
    assert_eq!(
        entry.path, source,
        "le chemin est celui donné, sans réécriture"
    );
    let proxy = entry
        .proxy
        .clone()
        .ok_or("proxy demandé mais absent de l'entrée")?;
    assert!(
        proxy.starts_with(bench.cache_dir()),
        "{} hors de {}",
        proxy.display(),
        bench.cache_dir().display()
    );
    assert!(proxy.is_file(), "{} absent", proxy.display());
    assert_eq!(probe_video(&proxy)?, "h264,960,540");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_frame_is_decoded_from_the_copy_and_from_its_proxy() -> TestResult {
    let Some(mut bench) = Bench::new("frame")? else {
        return Ok(());
    };
    let source = bench.source.clone();
    let report = bench.import(&source)?;
    let t = Timecode::new(5, 1)?;
    let native = bench.service.frame_at(report.id, t, FrameSize::Native)?;
    assert_eq!((native.width, native.height), (1920, 1080));
    assert_eq!(native.pts, t);
    assert!(has_a_picture(&native), "trame native noire");
    let proxy = bench.service.frame_at(report.id, t, FrameSize::Proxy)?;
    assert_eq!((proxy.width, proxy.height), (960, 540));
    assert_eq!(proxy.pts, t);
    assert!(has_a_picture(&proxy), "trame du proxy noire");
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_waveform_is_read_from_the_copy_and_its_peaks_written_in_the_cache() -> TestResult {
    let Some(mut bench) = Bench::new("waveform")? else {
        return Ok(());
    };
    let source = bench.source.clone();
    let report = bench.import(&source)?;
    let entry = bench.service.info(report.id)?;
    let extractor = FfmpegWaveformExtractor::new(PathBuf::from("ffmpeg"), Duration::from_secs(60));
    let buckets = NonZeroUsize::new(100).ok_or("zéro seau")?;
    let peaks = extractor.waveform(AudioSource::from(entry), None, buckets)?;
    assert_eq!(peaks.len(), 100);
    assert_sine_rms(&peaks);
    // Un cache à part pour les pics, lui aussi sous un nom accentué : le
    // service garde le sien, et la composition est celle de `waveform.rs`.
    let root = bench.root.join("pics — été ü");
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    let key = CacheKey {
        fingerprint: entry.fingerprint,
        category: CacheCategory::Waveform {
            range: None,
            buckets,
        },
    };
    let written = cache.get_or_create(key, |path| write_peaks(path, &peaks))?;
    assert!(
        written.starts_with(&root),
        "{} hors de {}",
        written.display(),
        root.display()
    );
    assert_eq!(read_peaks(&written)?, peaks);
    bench.cleanup()?;
    Ok(())
}
