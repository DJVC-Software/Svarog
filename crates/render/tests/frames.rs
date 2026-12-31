//! Le critère d'acceptation de SV-266, mesuré sur un vrai ffmpeg : la
//! fixture à huit pièces rend **exactement 50 trames et 2,000000 s**, et
//! l'image et le son sortent à la **même** longueur.
//!
//! **La géométrie, et pourquoi elle a bougé.** Le ticket l'écrit en quatre
//! trous de 0,017 s et quatre morceaux de 0,483 s ; ces bornes ne tombent
//! pas sur la trame, et le domaine les refuse désormais à la pose — c'est
//! la règle livrée. La fixture est donc sa contrepartie **alignée** :
//! quatre trous de deux trames (0,08 s) et quatre morceaux de 13, 10, 11 et
//! 8 trames (0,52 / 0,40 / 0,44 / 0,32 s), trou d'abord, pour une timeline
//! de 2 s exactement.
//!
//! **Deux trames de trou, et pas une.** À la pose de cette fixture, une
//! pièce d'**exactement une trame** disparaissait du rendu : six trous
//! d'une trame rendaient 2 trames, six clips d'une trame aussi. Ce
//! n'était ni `color`, ni l'arrondi, ni l'épinglage — `concat` émettait
//! le compte juste mais n'avançait pas, faute de durée de trame à
//! estimer sur un segment d'une seule trame. **SV-283 l'a fermé**
//! (`compile/concat.rs`), et `frames/residue.rs` mesure désormais le
//! compte juste. La fixture du critère garde ses trous de deux trames :
//! ce qu'elle mesure est la règle du domaine et l'épinglage, non ce
//! résidu-là.
//!
//! **Aucun fondu**, et le motif n'est plus celui-là. ~~Une poignée de
//! fondu élargit une pièce d'un nombre impair de demi-trames, et la pièce
//! n'est alors pas épinglée (SV-284, hors périmètre) : le critère ne
//! relèverait plus de la garantie mesurée.~~ **SV-284 a fermé cette
//! raison** : l'emprise rendue est calée sur la trame
//! (`compile/transitions/grid.rs`) et, sur une timeline dont les bornes
//! tombent sur la trame, les pièces d'un chemin de fondu sont épinglées
//! comme les autres. La fixture reste sans fondu par simple périmètre —
//! ce qu'elle mesure est la règle du domaine et l'épinglage —, et ce
//! qu'un fondu coûte au compte a son fichier (`transitions/counts.rs`).
//!
//! **Ce que chaque test garde, et il faut le dire une fois.** Le critère
//! ci-dessous porte **deux** cadences de source : à 25 i/s il passerait
//! même sans `compile/pin.rs`, et c'est le jeu à 12 i/s qui tue la
//! mutation. `frames/grids.rs` en joue quatre, dont celle qui vide une
//! branche et que seul `compile/capture.rs` rattrape ;
//! `frames/residue.rs` garde ce que SV-283 a fermé, sur trois
//! dispositions et deux cadences de **timeline** ; `frames/legacy.rs`
//! mesure ce qu'un projet écrit **avant** ce ticket rend encore.
//!
//! **La mesure d'avant, prise sur ce poste, ffmpeg 9.0.1** : la même
//! géométrie **alignée**, lue d'une source à 30 i/s, rendait **51
//! trames** avant l'épinglage, et **54** d'une source à 12 i/s. Celle du
//! ticket, **hors trame**, a la sienne dans `frames/legacy.rs`, qui la
//! rend encore.

// Un rendu non joué se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FontIndex, compile};
use svarog_timeline::{FrameRate, IdGen, MediaId, Timecode, Timeline, TimelineSettings};

mod common;
// Les fichiers sont dans `frames/`, où `cargo test` ne cherche aucune
// cible : un `mod grids;` nu en ferait un binaire de test de plus.
#[path = "frames/grids.rs"]
mod grids;
#[path = "frames/legacy.rs"]
mod legacy;
#[path = "frames/neutral.rs"]
mod neutral;
#[path = "frames/residue.rs"]
mod residue;
#[path = "frames/runs.rs"]
mod runs;

use common::{probe, run};
use runs::tiled;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les quatre trous, en trames de la timeline : deux chacun.
const GAPS: [i64; 4] = [2, 2, 2, 2];

/// Les quatre morceaux, en trames : 0,52 / 0,40 / 0,44 / 0,32 s.
const PIECES: [i64; 4] = [13, 10, 11, 8];

/// Ce que la fixture doit rendre, **dérivé** de sa géométrie : écrire 50
/// à côté de `GAPS` et `PIECES` laisserait l'attendu immobile quand la
/// fixture bouge.
fn total() -> Result<usize, Box<dyn StdError>> {
    Ok(usize::try_from(
        GAPS.iter().chain(PIECES.iter()).sum::<i64>(),
    )?)
}

/// Écrit en `path` huit secondes de `testsrc` 320 × 240 à `rate` avec un
/// sinus à 440 Hz, comme `scripts/fixtures.sh`.
fn source(binaries: &FfmpegBinaries, path: &Path, rate: &str) -> TestResult {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("testsrc=size=320x240:rate={rate}"));
    command.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]);
    command.args(["-t", "8", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "source lavfi")
}

/// 640 × 360 à 25 i/s sur une base de 48 kHz, quand les sources sont en
/// 4:3 et de cadences diverses.
fn settings() -> Result<TimelineSettings, Box<dyn StdError>> {
    settings_at(FrameRate::FPS_25)
}

/// Les mêmes réglages à la cadence `rate` : `frames/residue.rs` en joue
/// une **fractionnaire**, la seule mesure qui sépare la trame de la
/// timeline de celle qu'un `1/25` en dur écrirait.
fn settings_at(rate: FrameRate) -> Result<TimelineSettings, Box<dyn StdError>> {
    Ok(TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        rate,
        (640, 360),
    )?)
}

/// La fixture : une piste vidéo, un trou puis un morceau, quatre fois,
/// tous du même média et chacun lisant sa source depuis `starts[k]`.
///
/// Chaque borne est un multiple de la trame, par construction : le
/// domaine refuserait le contraire, et c'est la règle que ce test mesure.
fn eight_pieces(
    index: &MediaIndex,
    media: MediaId,
    starts: [Timecode; 4],
) -> Result<Timeline, Box<dyn StdError>> {
    tiled(index, media, &starts, (&GAPS, &PIECES))
}

/// Ce qu'un rendu de la fixture mesure : le compte de trames, puis la
/// durée du conteneur, celle du flux vidéo et celle du flux audio, en
/// secondes décimales.
///
/// Le flux vidéo à part du conteneur, et ce n'est pas un doublon : le
/// conteneur vaut le `max` de ses flux, et une image trop courte y
/// disparaît derrière un son juste (`common/probe.rs`).
struct Measured {
    frames: usize,
    container: Timecode,
    video: Timecode,
    audio: Timecode,
}

/// Le média sondé de `rate`, écrit dans `dir` s'il n'y est pas encore.
fn imported(
    binaries: &FfmpegBinaries,
    dir: &Path,
    rate: &str,
) -> Result<(MediaIndex, MediaId), Box<dyn StdError>> {
    let file = dir.join(format!("source-{}.mp4", rate.replace('/', "-")));
    if !file.exists() {
        source(binaries, &file, rate)?;
    }
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let media = index.import(&prober, &mut ids, &file)?;
    Ok((index, media))
}

/// Rend `timeline` dans `dir` sous le nom `name` et la mesure.
fn rendered(
    binaries: &FfmpegBinaries,
    timeline: &Timeline,
    index: &MediaIndex,
    at: (&Path, &str),
) -> Result<Measured, Box<dyn StdError>> {
    let fonts = FontIndex::default();
    let graph = compile(timeline, common::assets(index, &fonts), None, None)?;
    graph.validate()?;
    let file = common::render(binaries, &graph, at.0, at.1)?;
    Ok(Measured {
        // Le compte de trames d'abord : c'est lui le critère, et aucune
        // mesure de durée ne le remplace.
        frames: probe::frame_count(binaries, &file)?,
        container: probe::container_duration(binaries, &file)?,
        video: probe::video_duration(binaries, &file)?,
        audio: probe::audio_duration(binaries, &file)?,
    })
}

/// Rend la fixture à huit pièces sur une source à `rate`, lue depuis
/// `starts`, et la mesure.
fn measure(
    binaries: &FfmpegBinaries,
    dir: &Path,
    rate: &str,
    starts: [Timecode; 4],
) -> Result<Measured, Box<dyn StdError>> {
    let name = rate.replace('/', "-");
    let (index, media) = imported(binaries, dir, rate)?;
    let timeline = eight_pieces(&index, media, starts)?;
    assert_eq!(
        timeline.duration(),
        Timecode::new(2, 1)?,
        "la fixture dure deux secondes"
    );
    rendered(binaries, &timeline, &index, (dir, &format!("rendu-{name}")))
}

/// Les quatre débuts de source d'un jeu, en secondes décimales.
fn starts(values: [(i64, u32); 4]) -> Result<[Timecode; 4], Box<dyn StdError>> {
    let mut at = [Timecode::ZERO; 4];
    for (slot, (num, den)) in at.iter_mut().zip(values) {
        *slot = Timecode::new(num, den)?;
    }
    Ok(at)
}

/// Le critère : 50 trames, 2,000000 s, et l'image et le son à la même
/// longueur — **exactement**, non à une trame près : c'est ce que la
/// mesure donne, et une dérive de 40 ms passerait sous la tolérance.
///
/// **Deux cadences de source, et il en faut deux.** Sur une source à la
/// cadence de la timeline, ce test passe à l'identique avec `pin.rs`
/// retiré en entier : ce qu'il mesure alors, c'est la règle du domaine
/// seule. C'est le jeu à 12 i/s qui fait tomber l'épinglage — mesuré, 54
/// trames et 2,160000 s sans lui.
#[test]
fn the_eight_piece_fixture_renders_fifty_frames_and_two_seconds() -> TestResult {
    let Some(binaries) = common::ffmpeg("trames")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames")?;
    let two = Timecode::new(2, 1)?;
    for rate in ["25", "12"] {
        let measured = measure(
            &binaries,
            &dir,
            rate,
            starts([(0, 1), (1, 1), (2, 1), (3, 1)])?,
        )?;
        assert_eq!(
            measured.frames,
            total()?,
            "{rate} i/s : le compte de trames"
        );
        assert_eq!(measured.container, two, "{rate} i/s : la durée, exacte");
        assert_eq!(measured.audio, two, "{rate} i/s : le son, exact lui aussi");
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// L'invariant ne tient pas par chance sur un jeu de positions : les
/// mêmes huit pièces lisant d'autres débuts de source rendent aussi 50
/// trames. SV-081 en mesurait 51, puis 49, selon les débuts.
#[test]
fn the_same_eight_pieces_reading_other_source_starts_still_render_fifty() -> TestResult {
    let Some(binaries) = common::ffmpeg("trames, autres débuts")? else {
        return Ok(());
    };
    let dir = common::temp_dir("frames-starts")?;
    let two = Timecode::new(2, 1)?;
    for values in [
        [(7, 1_000), (1_007, 1_000), (2_007, 1_000), (3_007, 1_000)],
        [(253, 100), (0, 1), (401, 100), (1, 200)],
        // Hors de la grille de la source elle-même : un début de source
        // ne déplace aucune borne de piste, rien ne l'y contraint.
        [(1, 3), (2, 3), (4, 3), (5, 3)],
    ] {
        let measured = measure(&binaries, &dir, "25", starts(values)?)?;
        assert_eq!(measured.frames, total()?, "débuts {values:?}");
        assert_eq!(measured.container, two, "débuts {values:?}");
        assert_eq!(measured.audio, two, "débuts {values:?} : le son");
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
