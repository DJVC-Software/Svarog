//! Le critère de SV-076 sur un vrai ffmpeg : un calque dont le texte
//! porte une apostrophe, un deux-points et du cyrillique serbe, rendu
//! sans erreur, et des pixels allumés là où il se pose.
//!
//! Le média est **du noir** : tout pixel non noir de l'image rendue vient
//! du calque et de rien d'autre. Hors de l'intervalle du calque, la même
//! image est noire d'un bord à l'autre — c'est ce qui donne son sens à la
//! mesure d'en face : sans ce témoin, une image claire pourrait venir de
//! la source. Les deux assertions se tiennent l'une l'autre.
//!
//! La lecture est celle des octets : une trame extraite en niveaux de
//! gris bruts (`rawvideo`, `gray`), un octet par pixel, comptés par
//! bandes de l'image. Rien n'est jugé à l'œil.
//!
//! Le second test mesure l'échappement, l'endroit le plus piégeux du
//! graphe : le même graphe est rendu deux fois, une fois le texte écrit
//! dans le `filter_complex` — donc échappé par les deux niveaux
//! (`graph/escape.rs`) —, une fois le même texte lu d'un fichier
//! (`textfile=`), où rien ne s'échappe. Deux trames identiques, octet
//! pour octet, disent que l'échappement a livré les caractères voulus.
//!
//! La police est celle du poste, résolue par [`FontIndex::detect`] : le
//! registre sous Windows, `fc-list` ailleurs. Sans ffmpeg utilisable ou
//! sans aucune police connue, les tests le disent sur stderr et rendent
//! `Ok(())`, comme `tests/subtitles.rs`.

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
use svarog_render::{FilterGraph, FontIndex, compile};
use svarog_timeline::{
    Align, Anchor, Clip, FrameRate, IdGen, LayerId, Ratio, Rgba, TextLayer, TextStyle, TimeRange,
    Timecode, Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::run;

type TestResult = Result<(), Box<dyn StdError>>;

/// Résolution de la timeline, et du média noir qu'elle joue.
const RESOLUTION: (u32, u32) = (320, 240);

/// Apostrophe, deux-points et cyrillique serbe, dans un texte assez court
/// pour tenir dans la largeur à ce corps-là.
const CONTENT: &str = "Здраво: L'été";

/// Le calque est visible de 1 s à 2 s ; le rendu dure 3 s.
const VISIBLE: (i64, i64) = (1, 1);

/// Écrit en `path` 3 s de noir à 25 i/s, avec du silence.
fn black_media(binaries: &FfmpegBinaries, path: &Path) -> TestResult {
    let (width, height) = RESOLUTION;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!("color=c=black:size={width}x{height}:rate=25"));
    command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]);
    command.args(["-t", "3", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "média noir")
}

/// Le style du calque : blanc, sans contour ni fond, dans la police
/// `family`.
fn style(family: &str) -> TextStyle {
    TextStyle {
        font_family: family.to_owned(),
        size_px: 18,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: svarog_timeline::Finish::default(),
    }
}

/// Une piste vidéo des 3 s de `media`, et une piste texte d'un calque
/// centré, visible de 1 s à 2 s.
fn timeline(
    index: &MediaIndex,
    media: svarog_timeline::MediaId,
    family: &str,
) -> Result<Timeline, Box<dyn StdError>> {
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
    let titles = timeline.add_track(TrackKind::Text, "Titres")?;
    let id: LayerId = timeline.fresh()?;
    let visible = TimeRange::new(Timecode::new(VISIBLE.0, 1)?, Timecode::new(VISIBLE.1, 1)?)?;
    let mut layer = TextLayer::new(id, visible, CONTENT, style(family))?;
    layer.anchor = Anchor::Center;
    layer.set_position(Ratio::HALF, Ratio::HALF)?;
    timeline.add_layer(titles, layer)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Les octets d'une trame de `video` à `at` secondes, un par pixel :
/// `rawvideo` en `gray`, sans passer par un format d'image.
fn frame(binaries: &FfmpegBinaries, video: &Path, at: &str) -> Result<Vec<u8>, Box<dyn StdError>> {
    let raw = video.with_extension(format!("{at}.gray"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-ss", at]);
    command.arg("-i").arg(video);
    command.args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray"]);
    command.arg(&raw);
    run(command, "extraction de trame")?;
    let frame = fs::read(&raw)?;
    let (width, height) = RESOLUTION;
    let expected = (width * height) as usize;
    if frame.len() != expected {
        return Err(format!("trame de {} octets, {expected} attendus", frame.len()).into());
    }
    Ok(frame)
}

/// Les pixels clairs — au-dessus de la moitié de l'échelle — de la bande
/// horizontale `rows` de la trame.
fn lit(frame: &[u8], rows: std::ops::Range<u32>) -> usize {
    let width = RESOLUTION.0 as usize;
    let from = rows.start as usize * width;
    let to = rows.end as usize * width;
    frame[from..to].iter().filter(|&&pixel| pixel > 128).count()
}

/// Le graphe de la timeline, ses médias sondés et la police du poste.
fn graph_of(
    binaries: &FfmpegBinaries,
    dir: &Path,
    fonts: &FontIndex,
    family: &str,
) -> Result<FilterGraph, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let media = index.import(&prober, &mut IdGen::new(), &dir.join("noir.mp4"))?;
    let timeline = timeline(&index, media, family)?;
    let graph = compile(&timeline, common::assets(&index, fonts), None, None)?;
    graph.validate()?;
    Ok(graph)
}

/// Les familles qu'un poste porte à peu près toujours, et qui portent le
/// cyrillique : celle de Windows, puis les deux des distributions.
const FAMILIES: [&str; 3] = ["Arial", "DejaVu Sans", "Liberation Sans"];

/// La première de [`FAMILIES`] que le poste connaît.
fn family(fonts: &FontIndex) -> Option<&'static str> {
    FAMILIES
        .into_iter()
        .find(|family| fonts.resolve(family).is_some())
}

/// Ce qu'il faut sur le poste pour jouer ces tests : le ffmpeg que
/// `media` a vérifié, les polices qu'il déclare, et celle qui est
/// retenue.
struct Machine {
    binaries: FfmpegBinaries,
    fonts: FontIndex,
    family: &'static str,
}

/// Le poste sait-il jouer ce test ? `None` : il le dit sur stderr.
fn machine(test: &str) -> Result<Option<Machine>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(test)? else {
        return Ok(None);
    };
    let fonts = FontIndex::detect();
    let Some(family) = family(&fonts) else {
        eprintln!("{test} : aucune police courante sur ce poste, non joué");
        return Ok(None);
    };
    Ok(Some(Machine {
        binaries,
        fonts,
        family,
    }))
}

#[test]
fn a_layer_with_an_apostrophe_a_colon_and_cyrillic_lights_its_zone_and_nothing_else() -> TestResult
{
    let Some(Machine {
        binaries,
        fonts,
        family,
    }) = machine("text")?
    else {
        return Ok(());
    };
    let dir = common::temp_dir("text")?;
    black_media(&binaries, &dir.join("noir.mp4"))?;
    let graph = graph_of(&binaries, &dir, &fonts, family)?;
    let rendered = common::render(&binaries, &graph, &dir, "calque")?;

    // Le calque est centré : son bloc tient dans le tiers médian de la
    // hauteur, et le reste de l'image doit rester noir.
    let inside = frame(&binaries, &rendered, "1.5")?;
    let height = RESOLUTION.1;
    let middle = (height / 3)..(2 * height / 3);
    assert!(
        lit(&inside, middle.clone()) > 50,
        "le texte allume la bande centrale : {} pixels clairs",
        lit(&inside, middle.clone())
    );
    assert_eq!(
        lit(&inside, 0..middle.start),
        0,
        "au-dessus du bloc, l'image reste noire"
    );

    // Hors de l'intervalle du calque, la même image est noire partout :
    // sans cela, la mesure d'en face ne prouverait rien de `enable`.
    let outside = frame(&binaries, &rendered, "0.4")?;
    assert_eq!(
        lit(&outside, 0..height),
        0,
        "hors intervalle, tout est noir"
    );

    // Le dossier ne s'efface qu'après une mesure vérifiée : un échec le
    // laisse à inspecter, et un dossier temporaire qui reste n'invalide
    // rien.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn the_text_written_in_the_graph_draws_exactly_what_its_bytes_draw() -> TestResult {
    let Some(Machine {
        binaries,
        fonts,
        family,
    }) = machine("text-escape")?
    else {
        return Ok(());
    };
    let dir = common::temp_dir("text-escape")?;
    black_media(&binaries, &dir.join("noir.mp4"))?;
    let graph = graph_of(&binaries, &dir, &fonts, family)?;
    let rendered = common::render(&binaries, &graph, &dir, "echappe")?;

    // Le témoin : le même graphe, à ceci près que `drawtext` lit son
    // texte d'un fichier. Aucun échappement n'y intervient — c'est
    // l'image de référence des octets voulus.
    let witness = dir.join("texte.txt");
    fs::write(&witness, CONTENT)?;
    let mut by_file = graph.clone();
    let mut replaced = 0;
    for node in &mut by_file.nodes {
        for option in &mut node.args {
            if node.name == "drawtext" && option.0 == "text" {
                *option = ("textfile".to_owned(), witness.display().to_string());
                replaced += 1;
            }
        }
    }
    assert_eq!(replaced, 1, "un seul calque dans ce graphe");
    let reference = common::render(&binaries, &by_file, &dir, "temoin")?;

    assert_eq!(
        frame(&binaries, &rendered, "1.5")?,
        frame(&binaries, &reference, "1.5")?,
        "l'apostrophe, le deux-points et le cyrillique traversent les deux \
         niveaux d'échappement sans changer d'un pixel"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
