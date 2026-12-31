//! Le graphe du compilateur rendu par un vrai ffmpeg
//! (docs/INGENIERIE.md § 3.5) : deux médias `lavfi` de 3 s écrits dans un
//! dossier temporaire, importés dans un [`MediaIndex`] par le vrai
//! `ffprobe`, une timeline de 4 s — deux clips d'une seconde et demie
//! pris au milieu de chaque média, un trou d'une seconde entre eux —,
//! compilée, écrite dans un fichier que `-/filter_complex` lit, rendue en
//! MP4, et la sortie sondée : la durée à ± 1 trame, la résolution de la
//! timeline.
//!
//! Pas `fixtures::simple_cut()` : ses médias n'ont pas de durée connue —
//! la fixture nomme des identifiants sans index —, et une timeline
//! construite ici sur des médias sondés exerce en plus le trou, les
//! sources qui ne commencent pas à zéro et les instants fractionnaires.
//! Les médias sont en 320 × 240 dans une timeline 640 × 360 : `scale`
//! et `pad` ont à faire.
//!
//! La vitesse (SV-073) se juge sur la même chaîne, une piste d'un seul
//! clip : deux secondes de source à vitesse 2 rendent une seconde, deux
//! secondes et demie à vitesse 1/2 en rendent cinq. Deux durées sont
//! lues, celle du conteneur et celle du flux vidéo : depuis SV-074 le
//! son des clips entre au mélange, et `atempo` le rend quelques
//! millisecondes plus court que la durée exacte, si bien que c'est le
//! flux vidéo qui tient la durée du conteneur et qu'une vidéo trop
//! courte n'y paraîtrait pas. Une vitesse laissée hors du `trim` ou hors du
//! `setpts` raccourcit ou allonge le flux vidéo, jamais les deux mesures
//! du même côté : les deux rendus se tiennent.
//!
//! Pas de preset de sortie (SV-079 les branchera) : `libx264` au plus
//! rapide, et pas de `-t` : c'est au graphe de s'arrêter à la fin de la
//! timeline, et la sonde le vérifie dans les deux sens. Le lancement
//! lui-même — le graphe passé par un fichier, ses deux sorties en `-map`
//! — est celui que les tests de rendu partagent (`common::render`), qui
//! dit pourquoi le graphe ne passe pas par la ligne de commande. Le
//! ffmpeg est celui que `media` trouve et vérifie
//! ([`FfmpegBinaries::discover`]) ; sans ffmpeg utilisable sur ce poste,
//! le test le dit sur stderr et rend `Ok(())`, comme `tests/graph.rs`.

// Un rendu non joué se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex, Prober, Stream};
use svarog_render::{FontIndex, compile};
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, Ratio, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind,
};

mod common;

use common::run;

type TestResult = Result<(), Box<dyn StdError>>;

/// Résolution de la timeline : 16:9, quand les médias sont en 4:3.
const RESOLUTION: (u32, u32) = (640, 360);

/// Écrit en `path` 3 s de `testsrc` 320 × 240 à 25 i/s avec un sinus à
/// `frequency` Hz, comme `scripts/fixtures.sh`.
fn lavfi_media(binaries: &FfmpegBinaries, path: &Path, frequency: u32) -> TestResult {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("sine=frequency={frequency}:sample_rate=48000"));
    command.args(["-t", "3", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "média lavfi")
}

/// `n / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Les réglages de toutes les timelines d'ici : 16:9 à 25 i/s sur une
/// base de 48 kHz, quand les médias sont en 4:3.
fn settings() -> Result<TimelineSettings, Box<dyn StdError>> {
    Ok(TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        RESOLUTION,
    )?)
}

/// Une piste vidéo : 1,6 s de `first` depuis 0,5 s en `[0 ; 1,6)`, un
/// trou, 1,6 s de `second` depuis 1 s en `[2,4 ; 4)`. Durée : 4 s.
///
/// Quarante trames et non trente-sept et demie : chaque borne tombe sur la
/// trame de la timeline, ce que le domaine exige désormais (SV-266). Le
/// début de source, lui, reste libre — il ne déplace aucune borne.
fn timeline(
    index: &MediaIndex,
    first: MediaId,
    second: MediaId,
) -> Result<Timeline, Box<dyn StdError>> {
    let mut timeline = Timeline::new(settings()?);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let span = at(8, 5)?;
    for (media, source_start, position) in [
        (first, at(1, 2)?, at(0, 1)?),
        (second, at(1, 1)?, at(12, 5)?),
    ] {
        let media = index.media_ref(media).ok_or("média absent de l'index")?;
        let source = TimeRange::new(source_start, span)?;
        let clip = Clip::new(timeline.fresh()?, &media, source, position)?;
        timeline.add_clip(track, clip)?;
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// La durée du flux vidéo de `output`, que `ffprobe` donne en secondes
/// décimales : la sonde de `media` ne rend que celle du conteneur.
fn video_duration(binaries: &FfmpegBinaries, output: &Path) -> Result<Timecode, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffprobe());
    command.args(["-v", "error", "-select_streams", "v:0"]);
    command.args(["-show_entries", "stream=duration", "-of", "csv=p=0"]);
    command.arg(output);
    let probed = command.stdin(Stdio::null()).output()?;
    if !probed.status.success() {
        let stderr = String::from_utf8_lossy(&probed.stderr);
        return Err(format!(
            "durée du flux vidéo : ffprobe {} :\n{stderr}",
            probed.status
        )
        .into());
    }
    Ok(Timecode::from_decimal(
        String::from_utf8(probed.stdout)?.trim(),
    )?)
}

/// Ce que la sonde doit dire du rendu : `expected` à une trame près, du
/// conteneur comme du flux vidéo, et l'image de la timeline.
fn check(binaries: &FfmpegBinaries, output: &Path, expected: Timecode) -> TestResult {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let info = prober.probe(output)?;
    let frame = at(1, 25)?;
    for (what, measured) in [
        ("conteneur", info.duration),
        ("flux vidéo", video_duration(binaries, output)?),
    ] {
        let delta = measured.checked_sub(expected)?;
        assert!(
            at(-1, 25)? <= delta && delta <= frame,
            "{what} : durée {measured:?} s, attendu {expected:?} s à une trame près"
        );
    }
    let video = info
        .streams
        .iter()
        .find_map(|stream| match stream {
            Stream::Video { width, height, .. } => Some((*width, *height)),
            _ => None,
        })
        .ok_or("aucun flux vidéo dans le rendu")?;
    assert_eq!(video, RESOLUTION);
    Ok(())
}

/// Le rendu d'une piste d'un seul clip : `source` du média de 3 s écrit
/// dans `dir`, jouée à `speed` depuis zéro. Rend le chemin de la sortie.
fn one_clip(
    binaries: &FfmpegBinaries,
    dir: &Path,
    source: TimeRange,
    speed: Ratio,
) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("a.mp4");
    lavfi_media(binaries, &file, 440)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let id = index.import(&prober, &mut ids, &file)?;
    let mut timeline = Timeline::new(settings()?);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(id).ok_or("média absent de l'index")?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, at(0, 1)?)?;
    clip.speed = speed;
    timeline.add_clip(track, clip)?;
    timeline.check_invariants()?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    common::render(binaries, &graph, dir, "render")
}

#[test]
fn two_clips_and_a_gap_render_four_seconds_at_the_timeline_resolution() -> TestResult {
    let Some(binaries) = common::ffmpeg("compile")? else {
        return Ok(());
    };
    let dir = common::temp_dir("compile")?;
    let (first, second) = (dir.join("a.mp4"), dir.join("b.mp4"));
    lavfi_media(&binaries, &first, 440)?;
    lavfi_media(&binaries, &second, 880)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let first = index.import(&prober, &mut ids, &first)?;
    let second = index.import(&prober, &mut ids, &second)?;
    let timeline = timeline(&index, first, second)?;
    assert_eq!(timeline.duration(), at(4, 1)?);

    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    let output = common::render(&binaries, &graph, &dir, "render")?;
    check(&binaries, &output, at(4, 1)?)?;
    // Le dossier ne s'efface qu'après un rendu vérifié : un échec le laisse
    // à inspecter, et un dossier temporaire qui reste n'invalide rien.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn a_clip_at_double_speed_renders_in_half_its_source_duration() -> TestResult {
    let Some(binaries) = common::ffmpeg("vitesse double")? else {
        return Ok(());
    };
    let dir = common::temp_dir("double")?;
    let source = TimeRange::new(at(0, 1)?, at(2, 1)?)?;
    let output = one_clip(&binaries, &dir, source, Ratio::new(2, 1)?)?;
    check(&binaries, &output, at(1, 1)?)?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn a_clip_at_half_speed_renders_in_twice_its_source_duration() -> TestResult {
    let Some(binaries) = common::ffmpeg("demi-vitesse")? else {
        return Ok(());
    };
    let dir = common::temp_dir("half")?;
    let source = TimeRange::new(at(0, 1)?, at(5, 2)?)?;
    let output = one_clip(&binaries, &dir, source, Ratio::new(1, 2)?)?;
    check(&binaries, &output, at(5, 1)?)?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
