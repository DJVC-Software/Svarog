//! L'image de l'onglet du paquet Multicaméra (SV-536) : deux caméras et un
//! micro générés par `ffmpeg -f lavfi`, synchronisés par le paquet lancé
//! pour de bon ; la tête de lecture à 3 s, la touche 2 passe l'angle 2 à
//! l'antenne, et les vignettes montrent les deux angles tirés de l'album.
//! En grande fenêtre, puis en 1280 × 720. Ce que `just capture` écrit dans
//! `target/captures/`.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{Bench, SystemFont};

use super::example::{Asleep, example, only};
use super::paint::Painter;
use super::shown::Shown;
use super::takes::{filmed, laid, numpy};
use super::{Bounded, Site};

const LARGE: &str = "../../target/captures/paquet-multicam.png";
const SMALL: &str = "../../target/captures/paquet-multicam-1280.png";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_multicam_package_tab_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let test = "the_multicam_package_tab";
    let Some(examples) = example(test) else {
        return Ok(());
    };
    if !numpy(test) {
        return Ok(());
    }
    let site = Site::new("capture-multicam")?;
    filmed(&site)?;
    laid(&site)?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let (mut shown, session) = Shown::served(&site, &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    let album = site.dir.join("album");
    shown.until_shown("Médias")?;
    let wake: Arc<dyn svarog_review::Wake> = Arc::new(Asleep);
    let packages = only(&examples, "multicam");
    let journals = site.dir.join("journaux");
    let bench = Bench::start(
        runtime.runtime()?.handle(),
        packages,
        &journals,
        (session, wake),
    );
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.keep_album(album.clone());
    window.extend(bench);
    shown.harness.run_steps(32);
    switched(&mut shown)?;
    settled(&mut shown, &album)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}

/// Les trois prises choisies sur la timeline, synchronisées par le bouton
/// de l'onglet ; la tête de lecture à 3 s, la touche 2 passe l'angle 2 à
/// l'antenne.
fn switched(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    for take in ["camA.mp4", "camB.mp4", "micro.wav"] {
        added(shown, take)?;
    }
    shown.harness.get_by_label("Multicam").click();
    shown.until(|shown| shown.shows("Synchroniser les prises choisies"))?;
    shown
        .harness
        .get_by_label("Synchroniser les prises choisies")
        .click();
    let minute = Duration::from_secs(60);
    shown.until_within(minute, |shown| shown.shows("2 angle(s)"))?;
    for _ in 0..3 {
        shown
            .harness
            .key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
        shown.harness.step();
    }
    shown.harness.key_press(Key::Num2);
    shown.until(|shown| shown.shows("2 · Angle 2 · à l'antenne"))?;
    Ok(())
}

/// Maj+clic sur le clip `label` de la timeline : le plus à droite des
/// nœuds qui le nomment, le panneau Médias le nommant aussi.
fn added(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let nodes = shown.harness.query_all_by_label(label);
    let node = nodes.max_by(|a, b| left(a).total_cmp(&left(b)));
    let node = node.ok_or_else(|| format!("« {label} » absent"))?;
    node.click_modifiers(Modifiers::SHIFT);
    shown.harness.step();
    Ok(())
}

/// Dessine jusqu'à ce que l'album n'écrive plus rien depuis deux secondes :
/// les vignettes des angles sont alors arrivées.
fn settled(shown: &mut Shown, album: &Path) -> Result<(), Box<dyn StdError>> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let (mut count, mut since) = (0, Instant::now());
    loop {
        shown.harness.step();
        let now = files(album);
        if now != count {
            (count, since) = (now, Instant::now());
        }
        if count > 0 && since.elapsed() > Duration::from_secs(2) {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!("album jamais rempli : {count} fichiers").into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Le nombre de fichiers de l'album, dossier par média.
fn files(album: &Path) -> usize {
    fs::read_dir(album)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|folder| fs::read_dir(folder.path()).into_iter().flatten().flatten())
        .count()
}
