//! Le critère de SV-077 sur un vrai ffmpeg : un SRT cyrillique incrusté
//! dans un rendu, et une trame prise dans l'intervalle du sous-titre qui
//! n'est pas celle prise hors intervalle.
//!
//! Le média est **une couleur unie** et non `testsrc` : une mire bouge
//! d'elle-même, et deux de ses trames différeraient sans le moindre
//! sous-titre — le test ne pourrait pas échouer. Sur un fond constant,
//! seul le sous-titre peut faire la différence, et le même rendu sans
//! incrustation la mesure : ses deux trames sont identiques, octet pour
//! octet. Les deux assertions se tiennent l'une l'autre.
//!
//! La comparaison porte sur les octets de deux PNG extraits du MP4 rendu
//! : un fond uni encodé en H.264 se redécode identique d'une trame à
//! l'autre (mesuré), donc l'égalité est celle des images et non un
//! hasard de l'encodeur.
//!
//! Le `.srt` est écrit en UTF-8, converti en script ASS par
//! [`srt_to_ass`] et écrit tel quel : c'est la chaîne complète du ticket
//! — lecture du SRT, style, échappement du chemin dans le
//! `filter_complex` — qui est jouée. Sans ffmpeg utilisable sur ce poste,
//! le test le dit sur stderr et rend `Ok(())`, comme `tests/compile.rs`.

// Un rendu non joué se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{AssStyle, FontIndex, compile, srt_to_ass};
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::run;

type TestResult = Result<(), Box<dyn StdError>>;

/// Résolution de la timeline, et celle que le script ASS déclare.
const RESOLUTION: (u32, u32) = (320, 240);

/// Le sous-titre s'affiche de 1 s à 2 s ; le rendu dure 3 s.
const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nЗдраво, свете\n";

/// Écrit en `path` 3 s d'une couleur unie à 25 i/s, avec du silence.
fn flat_media(binaries: &FfmpegBinaries, path: &Path) -> TestResult {
    let (width, height) = RESOLUTION;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("color=c=0x1040a0:size={width}x{height}:rate=25"));
    command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]);
    command.args(["-t", "3", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "média uni")
}

/// Une piste vidéo d'un seul clip : les 3 s de `media`.
fn timeline(index: &MediaIndex, media: MediaId) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        RESOLUTION,
    )?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent de l'index")?;
    let source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(3, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, source, Timecode::new(0, 1)?)?;
    timeline.add_clip(track, clip)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Les octets de la trame de `video` à `at` secondes, extraite en PNG.
fn frame(binaries: &FfmpegBinaries, video: &Path, at: &str) -> Result<Vec<u8>, Box<dyn StdError>> {
    let png = video.with_extension(format!("{at}.png"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-ss", at]);
    command.arg("-i").arg(video);
    command.args(["-frames:v", "1", "-update", "1"]);
    command.arg(&png);
    run(command, "extraction de trame")?;
    Ok(fs::read(&png)?)
}

/// Rend la timeline sous `name`, avec le script ASS `burn_in` s'il y en
/// a un, et rend les trames à 1,5 s — dans l'intervalle du sous-titre —
/// et à 0,4 s — hors intervalle.
fn frames(
    binaries: &FfmpegBinaries,
    dir: &Path,
    name: &str,
    burn_in: Option<&Path>,
) -> Result<(Vec<u8>, Vec<u8>), Box<dyn StdError>> {
    let rendered = rendered(binaries, (dir, name), None, burn_in)?;
    Ok((
        frame(binaries, &rendered, "1.5")?,
        frame(binaries, &rendered, "0.4")?,
    ))
}

/// Le fichier de la timeline rendue sous `name` dans `dir`, sur `range`
/// ou en entier, avec le script `burn_in` s'il y en a un.
fn rendered(
    binaries: &FfmpegBinaries,
    (dir, name): (&Path, &str),
    range: Option<TimeRange>,
    burn_in: Option<&Path>,
) -> Result<PathBuf, Box<dyn StdError>> {
    let media_path = dir.join("uni.mp4");
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let media = index.import(&prober, &mut IdGen::new(), &media_path)?;
    let timeline = timeline(&index, media)?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), range, burn_in)?;
    graph.validate()?;
    common::render(binaries, &graph, dir, name)
}

/// Le script ASS de [`SRT`], écrit dans `dir`.
fn ass_script(dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let style = AssStyle {
        positions: Vec::new(),
        font: "DejaVu Sans".to_owned(),
        size: NonZeroU32::new(36).ok_or("taille nulle")?,
        margin: 20,
        preset: None,
        karaoke: None,
    };
    let path = dir.join("sr.ass");
    fs::write(&path, srt_to_ass(SRT, &style, RESOLUTION)?)?;
    Ok(path)
}

#[test]
fn a_cyrillic_subtitle_burnt_in_changes_the_frames_of_its_interval_only() -> TestResult {
    let Some(binaries) = common::ffmpeg("subtitles")? else {
        return Ok(());
    };
    let dir = common::temp_dir("subtitles")?;
    flat_media(&binaries, &dir.join("uni.mp4"))?;

    // Le témoin : sans incrustation, rien ne bouge entre les deux
    // instants. Une différence ici voudrait dire que la source ou
    // l'encodage bougent d'eux-mêmes, et l'assertion suivante ne
    // prouverait plus rien.
    let (inside, outside) = frames(&binaries, &dir, "sans", None)?;
    assert_eq!(
        inside, outside,
        "sans sous-titre, les deux trames sont la même image"
    );

    let ass = ass_script(&dir)?;
    let (inside, outside) = frames(&binaries, &dir, "avec", Some(&ass))?;
    assert_ne!(
        inside, outside,
        "la trame de l'intervalle porte le sous-titre, l'autre non"
    );
    // La trame sous-titrée n'est pas non plus celle du rendu sans
    // incrustation : le texte est bien dans l'image, et non une trame
    // hors intervalle qui aurait changé.
    let (_, plain) = frames(&binaries, &dir, "sans", None)?;
    assert_eq!(outside, plain, "hors intervalle, l'image est intacte");
    assert_ne!(inside, plain);

    // Le dossier ne s'efface qu'après un rendu vérifié : un échec le
    // laisse à inspecter, et un dossier temporaire qui reste n'invalide
    // rien.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// SV-479 : un morceau de la lecture porte les répliques que la fenêtre ne
/// dessine pas. Rendue de 1 s à 3 s, la fenêtre montre le sous-titre à
/// sa trame de 0,5 s — 1,5 s sur la timeline — et rien à 1,5 s — 2,5 s.
#[test]
fn a_window_burns_the_subtitle_at_its_timeline_instants() -> TestResult {
    let Some(binaries) = common::ffmpeg("subtitles")? else {
        return Ok(());
    };
    let dir = common::temp_dir("subtitles-window")?;
    flat_media(&binaries, &dir.join("uni.mp4"))?;
    let window = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(2, 1)?)?;
    let ass = ass_script(&dir)?;
    let burnt = rendered(&binaries, (&dir, "avec"), Some(window), Some(&ass))?;
    let bare = rendered(&binaries, (&dir, "sans"), Some(window), None)?;
    let (inside, after) = (
        frame(&binaries, &burnt, "0.5")?,
        frame(&binaries, &burnt, "1.5")?,
    );
    assert_ne!(
        inside,
        frame(&binaries, &bare, "0.5")?,
        "le sous-titre est à 1,5 s"
    );
    assert_eq!(after, frame(&binaries, &bare, "1.5")?, "rien à 2,5 s");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
