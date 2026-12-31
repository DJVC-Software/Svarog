//! L'image de la timeline qui se lit (SV-395) : la bande d'images des
//! clips vidéo et la forme d'onde du clip audio, rendues par le serveur de
//! la fenêtre et gardées par son album ; ce que `just capture` écrit dans
//! `target/captures/timeline.png`, l'écran large, et
//! `target/captures/timeline-seule.png`, une fenêtre étroite, zoomée d'un
//! cran ; plan2 choisi sur l'une et l'autre.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Event, Modifiers, MouseWheelUnit, TouchPhase, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::paint::Painter;
use super::shown::{FRAME, Shown};
use super::{Bounded, Site, montage};

type TestResult = Result<(), Box<dyn StdError>>;

/// Ce que l'album attend sans rien recevoir de plus avant la capture.
const QUIET: Duration = Duration::from_secs(4);
/// Ce que toutes les images de la timeline peuvent prendre au plus.
const LONGEST: Duration = Duration::from_secs(120);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_timeline_is_written_as_a_picture() -> TestResult {
    capture("capture-timeline", [1600.0, 900.0], "timeline.png", 0)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_timeline_alone_is_written_as_a_picture() -> TestResult {
    capture(
        "capture-timeline-seule",
        [1000.0, 560.0],
        "timeline-seule.png",
        1,
    )
}

/// La fenêtre de `screen` points sur le projet de test, zoomée `zoom` crans,
/// l'album gardé sous le dossier de l'épreuve, capturée en `picture` une
/// fois l'album rempli.
fn capture(test: &str, screen: [f32; 2], picture: &str, zoom: usize) -> TestResult {
    let site = Site::new(test)?;
    if !montage::write(&site, test)? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(screen[0], screen[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    let album = site.dir.join("album");
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.keep_album(album.clone());
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("V1")?;
    zoom_in(&mut shown, zoom);
    choose(&mut shown, "plan2.mp4")?;
    filled(&mut shown, &album)?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/captures")
        .join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// `steps` crans de molette sous Ctrl, le pointeur au début du temps sur
/// la rangée de V1.
fn zoom_in(shown: &mut Shown, steps: usize) {
    let v1 = shown.harness.get_by_label("V1").rect();
    shown
        .harness
        .hover_at(pos2(v1.right() + 60.0, v1.center().y));
    shown.harness.step();
    for _ in 0..steps {
        shown.harness.event(Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, 1.0),
            phase: TouchPhase::Move,
            modifiers: Modifiers::CTRL,
        });
        shown.harness.run_steps(4);
    }
}

/// Un clic sur le clip `label` de la timeline : le plus à droite des
/// nœuds qui le nomment, la ligne de son média étant à gauche.
fn choose(shown: &mut Shown, label: &str) -> TestResult {
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let nodes = shown.harness.query_all_by_label(label);
    let node = nodes.max_by(|a, b| left(a).total_cmp(&left(b)));
    node.ok_or_else(|| format!("« {label} » absent"))?.click();
    shown.harness.step();
    Ok(())
}

/// Des images jusqu'à ce que l'album ait écrit une forme d'onde et n'ait
/// plus rien écrit depuis [`QUIET`].
pub(super) fn filled(shown: &mut Shown, album: &Path) -> TestResult {
    let deadline = Instant::now() + LONGEST;
    let (mut count, mut since) = (0, Instant::now());
    loop {
        shown.harness.step();
        let files = written(album);
        if files.0 != count {
            (count, since) = (files.0, Instant::now());
        }
        if files.1 && since.elapsed() > QUIET {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!("album jamais rempli : {count} fichiers").into());
        }
        std::thread::sleep(Duration::from_secs_f32(FRAME));
    }
}

/// Le nombre de fichiers de l'album, et vrai s'il porte une forme d'onde.
fn written(album: &Path) -> (usize, bool) {
    let files: Vec<String> = fs::read_dir(album)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|folder| fs::read_dir(folder.path()).into_iter().flatten().flatten())
        .map(|file| file.file_name().to_string_lossy().into_owned())
        .collect();
    let waved = files.iter().any(|name| name.starts_with("wave-"));
    (files.len(), waved)
}
