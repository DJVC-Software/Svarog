//! Le rendu d'une fenêtre, éprouvé sur un vrai ffmpeg (SV-081).
//!
//! Une timeline de 10 s bâtie sur des médias `lavfi` — un clip en
//! `[0, 3)`, un trou en `[3, 4)`, un clip en `[4, 10)` —, rendue deux
//! fois : entière, et sur la fenêtre `[2, 4)`. La fenêtre y prend une
//! pièce **taillée au milieu d'un clip** et une pièce entière, le cas
//! qui exerce à la fois le retaillage des bornes de source et le trou.
//!
//! Quatre mesures, dans cet ordre, parce que chacune garde ce que la
//! suivante ne voit pas : le **compte de trames** (50, par `ffprobe
//! -count_frames`), la **durée** du conteneur et du flux à une trame près
//! — le critère du ticket, mot pour mot —, les **empreintes par trame**
//! de deux rendus sans perte (0 écart sur 50), puis le **`ssim`** du
//! ticket, asserté `>= 0,99`. Le compte vient en premier parce que
//! `ssim` ne se plaint **jamais** d'une différence de longueur : mesuré,
//! une référence de 50 trames contre un candidat de 25 **sort en 0** —
//! le filtre tient la dernière trame du plus court et continue de
//! comparer.
//!
//! **Le critère du ticket ne peut pas prouver l'alignement**, et c'est
//! pourquoi les empreintes existent. Ce que le seuil voit dépend du
//! contenu comparé, non de la justesse de la coupe : la fenêtre du test
//! décalée d'une trame mesure `0,980643` et tombe, mais **parce que la
//! seconde moitié de la fenêtre est le trou noir** ; le même média en
//! plein cadre, sans trou, décalé d'une trame, mesure `0,997693` et
//! **passe**. Le `>= 0,99` n'est qu'un garde-fou de non-régression
//! grossière ; la preuve est ailleurs, catégorique et sans seuil.
//!
//! **Les deux instruments sont étalonnés, chacun par une mesure qui doit
//! descendre.** Les empreintes ont leur propre test
//! ([`the_frame_hashes_see_a_single_frame_of_drift`] : 26 écarts sur 50
//! pour une trame de décalage) ; le `ssim`, lui, se voit redemander dans
//! le test d'acceptation même, sans rendu de plus, une fenêtre
//! volontairement **fausse** du rendu entier — `0,740398` mesuré, contre
//! `0,999146` alignée. Sans cet étalonnage, un `ssim` câblé de travers,
//! qui rendrait toujours une valeur haute, laisserait l'assertion du
//! critère vide.
//!
//! **Deux géométries, non une.** La première a les deux grilles
//! confondues, sources et timeline à 25 i/s. La seconde
//! ([`a_source_grid_that_differs_from_the_timeline_still_cuts_on_the_frame`])
//! lit des sources à 30000/1001 dans la même timeline à 25 i/s : c'est là
//! qu'une borne posée en temps de **source** pourrait tomber entre deux
//! trames de la source sans que la grille de la timeline s'en aperçoive.
//!
//! Sans ffmpeg utilisable, le test le dit sur stderr et rend `Ok(())`,
//! comme `tests/compile.rs` — sauf si `SVAROG_REQUIRE_FFMPEG` est posée,
//! auquel cas le saut devient une erreur. La recette `test` du justfile
//! et le job `test` de la CI la posent (`common::ffmpeg`).

// Le ssim mesuré et un rendu non joué se disent au lecteur du journal de
// test ; le test n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FilterGraph, FontIndex, compile};
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::{probe, run};

type TestResult = Result<(), Box<dyn StdError>>;

/// Résolution de la timeline : 16:9, quand les médias sont en 4:3, comme
/// `tests/compile.rs` — `scale` et `pad` ont à faire.
const RESOLUTION: (u32, u32) = (640, 360);

/// `n / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Écrit en `path` 10 s de `testsrc` 320 × 240 à `rate` i/s avec un sinus
/// à `frequency` Hz, comme `scripts/fixtures.sh`.
///
/// `rate` est la cadence **de la source**, que le test choisit
/// indépendamment de celle de la timeline.
fn lavfi_media(binaries: &FfmpegBinaries, path: &Path, frequency: u32, rate: &str) -> TestResult {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("testsrc=size=320x240:rate={rate}"));
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("sine=frequency={frequency}:sample_rate=48000"));
    command.args(["-t", "10", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "média lavfi")
}

/// La timeline de 10 s, toujours à 25 i/s : 3 s de `first` en `[0, 3)`,
/// un trou d'une seconde, 6 s de `second` depuis 1 s en `[4, 10)`.
fn timeline(
    index: &MediaIndex,
    first: MediaId,
    second: MediaId,
) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        RESOLUTION,
    )?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    for (media, source, position) in [
        (first, TimeRange::new(at(0, 1)?, at(3, 1)?)?, at(0, 1)?),
        (second, TimeRange::new(at(1, 1)?, at(6, 1)?)?, at(4, 1)?),
    ] {
        let media = index.media_ref(media).ok_or("média absent de l'index")?;
        let clip = Clip::new(timeline.fresh()?, &media, source, position)?;
        timeline.add_clip(track, clip)?;
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Les deux médias de 10 s cadencés à `rate`, sondés dans un index.
fn media(
    binaries: &FfmpegBinaries,
    dir: &Path,
    rate: &str,
) -> Result<(MediaIndex, MediaId, MediaId), Box<dyn StdError>> {
    let (first, second) = (dir.join("a.mp4"), dir.join("b.mp4"));
    lavfi_media(binaries, &first, 440, rate)?;
    lavfi_media(binaries, &second, 880, rate)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let first = index.import(&prober, &mut ids, &first)?;
    let second = index.import(&prober, &mut ids, &second)?;
    Ok((index, first, second))
}

/// Compile `timeline` sur `window` et rend le graphe validé.
fn graph_of(
    timeline: &Timeline,
    index: &MediaIndex,
    window: Option<TimeRange>,
) -> Result<FilterGraph, Box<dyn StdError>> {
    let fonts = FontIndex::default();
    let graph = compile(timeline, common::assets(index, &fonts), window, None)?;
    graph.validate()?;
    Ok(graph)
}

/// La mesure 3 : combien de trames de la fenêtre diffèrent de la même
/// fenêtre du rendu entier, les deux rendus **sans perte**.
///
/// Position par position, jamais par `diff` : une comparaison qui
/// réaligne deux suites masque exactement le décalage cherché.
fn drift(
    binaries: &FfmpegBinaries,
    dir: &Path,
    graphs: (&FilterGraph, &FilterGraph),
) -> Result<usize, Box<dyn StdError>> {
    let whole = common::render_lossless(binaries, graphs.0, dir, "whole-raw")?;
    let part = common::render_lossless(binaries, graphs.1, dir, "part-raw")?;
    let cut = Some("trim=start=2:end=4,setpts=PTS-STARTPTS");
    let expected = probe::frame_hashes(binaries, &whole, cut)?;
    let rendered = probe::frame_hashes(binaries, &part, None)?;
    assert_eq!(expected.len(), 50, "la fenêtre du rendu entier");
    assert_eq!(rendered.len(), 50, "le rendu de la fenêtre");
    Ok(expected
        .iter()
        .zip(&rendered)
        .filter(|(here, there)| here != there)
        .count())
}

/// La mesure 4 : le `ssim` du ticket, **et son étalonnage**.
///
/// L'assertion `>= 0,99` ne vaut que si la mesure sait descendre. Le même
/// appel, sur la fenêtre `[0, 2)` du rendu entier là où le fichier rendu
/// porte `[2, 4)`, doit donc tomber **sous** le seuil.
fn measured_ssim(binaries: &FfmpegBinaries, whole: &Path, part: &Path) -> TestResult {
    let aligned = probe::ssim(binaries, whole, part, "trim=start=2:end=4")?;
    eprintln!("fenêtre [2, 4) contre le rendu entier : ssim All = {aligned:.6}");
    assert!(aligned >= 0.99, "ssim {aligned:.6} sous 0,99");
    let wrong = probe::ssim(binaries, whole, part, "trim=start=0:end=2")?;
    eprintln!("fenêtre [0, 2) contre le rendu de [2, 4) : ssim All = {wrong:.6}");
    assert!(
        wrong < 0.99,
        "une fenêtre fausse mesure {wrong:.6} : le ssim ne sait pas descendre"
    );
    Ok(())
}

#[test]
fn a_window_renders_the_same_two_seconds_as_the_whole_timeline() -> TestResult {
    let Some(binaries) = common::ffmpeg("fenêtre")? else {
        return Ok(());
    };
    let dir = common::temp_dir("window")?;
    let (index, first, second) = media(&binaries, &dir, "25")?;
    let timeline = timeline(&index, first, second)?;
    assert_eq!(timeline.duration(), at(10, 1)?);
    let window = TimeRange::new(at(2, 1)?, at(2, 1)?)?;
    let whole = graph_of(&timeline, &index, None)?;
    let part = graph_of(&timeline, &index, Some(window))?;
    let whole_file = common::render(&binaries, &whole, &dir, "whole")?;
    let part_file = common::render(&binaries, &part, &dir, "part")?;

    // 1. Le compte de trames, avant tout ssim.
    assert_eq!(probe::frame_count(&binaries, &whole_file)?, 250, "entier");
    assert_eq!(probe::frame_count(&binaries, &part_file)?, 50, "[2, 4)");
    // 2. La durée, à une trame près — le critère du ticket.
    probe::check_duration(&binaries, &whole_file, at(10, 1)?)?;
    probe::check_duration(&binaries, &part_file, at(2, 1)?)?;
    // 3. La preuve d'alignement : les mêmes trames, sans perte.
    let drifted = drift(&binaries, &dir, (&whole, &part))?;
    assert_eq!(drifted, 0, "trames différentes sur 50");
    // 4. Le ssim du ticket, et son étalonnage.
    measured_ssim(&binaries, &whole_file, &part_file)?;

    // Le dossier ne s'efface qu'après une mesure réussie : un échec le
    // laisse à inspecter, et un dossier temporaire qui reste n'invalide
    // rien.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// La même fenêtre, sur des sources dont la grille de trames **ne
/// coïncide pas** avec celle de la timeline : 30000/1001 i/s lues dans
/// une timeline à 25.
///
/// C'est la géométrie que le test ci-dessus ne joue pas. Les bornes que
/// le compilateur écrit sont des temps de **source** (`trim`), et rien ne
/// garantit a priori qu'une borne prise sur la grille de la timeline
/// tombe sur celle de la source : c'est le `fps` de branche qui doit la
/// ramener. Mesuré ici, il le fait — et le jour où il ne le ferait plus,
/// c'est ce test qui tomberait, l'autre restant vert.
#[test]
fn a_source_grid_that_differs_from_the_timeline_still_cuts_on_the_frame() -> TestResult {
    let Some(binaries) = common::ffmpeg("grilles différentes")? else {
        return Ok(());
    };
    let dir = common::temp_dir("window-grids")?;
    let (index, first, second) = media(&binaries, &dir, "30000/1001")?;
    let timeline = timeline(&index, first, second)?;
    let window = TimeRange::new(at(2, 1)?, at(2, 1)?)?;
    let whole = graph_of(&timeline, &index, None)?;
    let part = graph_of(&timeline, &index, Some(window))?;
    let drifted = drift(&binaries, &dir, (&whole, &part))?;
    assert_eq!(drifted, 0, "trames différentes sur 50, sources à 29,97");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Ce que la mesure 3 vaut : la même comparaison, la fenêtre décalée
/// d'une trame, doit trouver des écarts.
///
/// Sans ce test, rien ne dirait que les empreintes savent tomber — et le
/// ticket demande une barrière qui tombe si le découpage décale d'une
/// trame.
#[test]
fn the_frame_hashes_see_a_single_frame_of_drift() -> TestResult {
    let Some(binaries) = common::ffmpeg("décalage d'une trame")? else {
        return Ok(());
    };
    let dir = common::temp_dir("window-drift")?;
    let (index, first, second) = media(&binaries, &dir, "25")?;
    let timeline = timeline(&index, first, second)?;
    let whole = graph_of(&timeline, &index, None)?;
    let raw = common::render_lossless(&binaries, &whole, &dir, "whole-raw")?;

    let cut = "trim=start=2:end=4,setpts=PTS-STARTPTS";
    let off = "trim=start=2.04:end=4.04,setpts=PTS-STARTPTS";
    let aligned = probe::frame_hashes(&binaries, &raw, Some(cut))?;
    let drifted_by_one = probe::frame_hashes(&binaries, &raw, Some(off))?;
    assert_eq!(aligned.len(), 50);
    assert_eq!(drifted_by_one.len(), 50);
    let differing = aligned
        .iter()
        .zip(&drifted_by_one)
        .filter(|(here, there)| here != there)
        .count();
    assert!(
        differing > 0,
        "une trame de décalage doit se voir : {differing} écart(s)"
    );
    eprintln!("décalage d'une trame : {differing} empreintes sur 50 diffèrent");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
