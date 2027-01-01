//! La bibliothèque depuis la fenêtre attachée à son serveur (SV-390) : un
//! son de la catégorie Musique, `Ajouter` cliqué, entre au projet par
//! `media_import` et se pose à la tête de lecture sur la piste de son ;
//! glissé sur la piste et lâché, il se pose là où il est lâché (SV-393) ;
//! et l'image du panneau, que `just capture` écrit.
//!
//! La bibliothèque est sous la racine du serveur du site : celui de la
//! fenêtre l'a pour racine de plus (`cmd/svarog-review/src/library.rs`),
//! celui de l'épreuve n'en a qu'une. Le projet est celui de `montage.rs`,
//! dont la seule piste de son est « Voix », sans piste « Musique » ; la
//! tête de lecture est en zéro. Les sons sont tirés de `sine` par ffmpeg.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use egui::{Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{Phase, SystemFont};
use svarog_timeline::Timecode;

use super::paint::Painter;
use super::patience::patiently;
use super::shown::Shown;
use super::{Bounded, Site, TestResult, montage};

/// La fenêtre capturée, en points.
const SCREEN: [f32; 2] = [1600.0, 900.0];
/// Où `just capture` dépose l'image de la bibliothèque.
const PICTURE: &str = "../../target/captures/bibliotheque.png";

/// Un son de `seconds` secondes à `frequency` Hz, écrit en `path`.
pub(super) fn sine(path: &Path, frequency: u32, seconds: u32) -> TestResult {
    let source = format!("sine=frequency={frequency}:duration={seconds}");
    let status = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", &source])
        .arg(path)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg : {status}").into());
    }
    Ok(())
}

/// La bibliothèque sous la racine du site, `sounds` dans sa catégorie
/// Musique, et la fenêtre attachée qui la montre ; `None` sans les médias
/// du projet de test.
pub(super) fn shelved(
    site: &Site,
    runtime: &Bounded,
    sounds: &[(&str, u32, u32)],
) -> Result<Option<(Shown, Painter)>, Box<dyn StdError>> {
    if !montage::write(site, "bibliotheque")? {
        return Ok(None);
    }
    let library = site.root.join("bibliotheque");
    for category in ["Musique", "Bruitages", "Voix", "Images"] {
        fs::create_dir_all(library.join(category))?;
    }
    for (name, frequency, seconds) in sounds {
        sine(&library.join("Musique").join(name), *frequency, *seconds)?;
    }
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(site, site.server(), runtime, builder)?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.shelve(library);
    shown.until_shown("Bibliothèque")?;
    shown.harness.get_by_label("Bibliothèque").click();
    shown.harness.step();
    Ok(Some((shown, painter)))
}

/// Vrai si la piste « Voix » porte un clip de `name` qui commence en `at`.
fn laid(shown: &Shown, name: &str, at: Timecode) -> bool {
    let Some(window) = shown.harness.state().as_ref() else {
        return false;
    };
    let Phase::Attached(desk) = window.review().phase() else {
        return false;
    };
    let lanes = desk.scene().lanes();
    let voice = lanes.iter().find(|lane| lane.name == "Voix");
    voice.is_some_and(|lane| {
        lane.clips
            .items()
            .iter()
            .any(|block| block.label == name && block.span.start() == at)
    })
}

/// LE CRITÈRE de SV-390 : `Ajouter` sur un son de la bibliothèque le fait
/// entrer au projet et le pose à la tête de lecture, sur la première piste
/// de son faute de piste « Musique ».
///
/// Les mutations qu'il tue : la pose oubliée après l'import ; la pose
/// partie avant la scène relue, qui ne trouverait pas le média.
#[test]
fn a_sound_added_from_the_library_lands_at_the_playhead_on_the_audio_track() -> TestResult {
    let site = Site::new("bibliotheque")?;
    let runtime = Bounded::new()?;
    let sounds = [("Nappe.wav", 330, 2)];
    let Some((mut shown, _)) = shelved(&site, &runtime, &sounds)? else {
        return Ok(());
    };
    shown.until_shown("Nappe")?;
    shown.harness.get_by_label("Ajouter").click();
    // L'import puis l'insertion partent après l'image du moniteur en vol,
    // que le serveur rend en secondes sur un poste chargé : la patience
    // des rendus, pas celle du harnais.
    patiently(&mut shown, |shown| laid(shown, "Nappe.wav", Timecode::ZERO))?;
    Ok(())
}

/// Le rectangle du nœud `label` le plus bas de l'écran : le clip de la
/// timeline, sous la liste des médias qui porte le même nom.
fn lowest(shown: &Shown, label: &str) -> Result<Rect, String> {
    let nodes = shown.harness.query_all_by_label(label);
    let low = nodes.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    Ok(low.ok_or_else(|| format!("« {label} » absent"))?.rect())
}

/// LE CRITÈRE de SV-393 : un son de la bibliothèque glissé et lâché sur
/// « Voix », deux secondes après le début de voix.wav, s'y pose à cet
/// instant. voix.wav commence à 1 s, la vue montre 40 points par seconde :
/// le lâcher tombe à 3 s.
///
/// Les mutations qu'il tue : le lâcher jamais lu, rien ne part ; l'instant
/// du lâcher perdu, le son posé à la tête de lecture, en zéro.
#[test]
fn a_sound_dragged_from_the_library_lands_where_it_is_dropped() -> TestResult {
    let site = Site::new("bibliotheque-glisse")?;
    let runtime = Bounded::new()?;
    let sounds = [("Nappe.wav", 330, 2)];
    let Some((mut shown, _)) = shelved(&site, &runtime, &sounds)? else {
        return Ok(());
    };
    shown.until_shown("Nappe")?;
    let from = shown.harness.get_by_label("Nappe").rect().center();
    let voice = lowest(&shown, "voix.wav")?;
    let to = pos2(voice.left() + 80.0, voice.center().y);
    let three = Timecode::new(3, 1)?;
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.hover_at(to);
    shown.harness.step();
    shown.harness.drop_at(to);
    shown.harness.step();
    patiently(&mut shown, |shown| laid(shown, "Nappe.wav", three))?;
    Ok(())
}

/// Le panneau sur la catégorie Musique, quatre sons et leurs durées.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_library_is_written_as_a_picture() -> TestResult {
    let site = Site::new("capture-bibliotheque")?;
    let runtime = Bounded::new()?;
    let sounds = [
        ("Nappe ambiante.wav", 220, 12),
        ("Pulsation lo-fi.wav", 330, 95),
        ("Montée orchestrale.wav", 440, 7),
        ("Générique de fin.wav", 523, 38),
    ];
    let Some((mut shown, painter)) = shelved(&site, &runtime, &sounds)? else {
        return Ok(());
    };
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until(|shown| shown.shows("1:35"))?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    painter.paint(&shown.harness).save(&path)
}

/// Où `just capture` dépose l'image de la catégorie Bruitages (SV-476).
const EFFECTS_PICTURE: &str = "../../target/captures/bibliotheque-bruitages.png";

/// Ce qu'on attend au plus la génération de la bibliothèque : quinze noms
/// de quatre variantes, synthétisés en Rust non optimisé, pendant que le
/// harnais dessine chaque image. Elle prend trois à quatre secondes sur
/// un poste de travail chargé, et peut passer les dix secondes du harnais
/// sur un runner chargé : c'est ce que dit la durée de l'échec macOS
/// (SV-528).
const GENERATION: Duration = Duration::from_secs(60);

/// La catégorie Bruitages montrée, sa génération finie : « whoosh 4 »,
/// la dernière variante du dernier nom, paraît.
///
/// Piège (SV-528) : « boing 1 », la première écrite, paraît dès la
/// relecture qui suit son écriture, quand la génération ne fait que
/// commencer. Une épreuve qui rangeait un dossier là laissait le
/// rangement refaire la génération en même temps que la fenêtre (le
/// rangement la complète d'abord, `sfx::shelve`), sous l'attente de dix
/// secondes de la ligne qui dit le rangement.
pub(super) fn effects_shown(shown: &mut Shown) -> TestResult {
    shown.harness.get_by_label("Bruitages").click();
    shown.harness.step();
    // La génération finit sur son fil, qui ne réveille que la fenêtre :
    // `until_shown` n'attend que les réponses du serveur, et la dernière
    // est souvent déjà passée. L'attente se fait donc image par image
    // (SV-509).
    shown.until_within(GENERATION, |shown| shown.shows("whoosh 4"))?;
    Ok(())
}

/// LE CRITÈRE de SV-476 dans la fenêtre : la catégorie Bruitages, vide au
/// départ, se remplit de la bibliothèque générée, rangée par nom, et une
/// variante glissée sur « Voix » s'y pose là où elle est lâchée.
///
/// Les mutations qu'il tue : la génération jamais lancée par la fenêtre,
/// la catégorie restant vide ; les variantes montrées sans leur nom.
#[test]
fn a_sound_effect_shown_by_name_is_dragged_onto_the_timeline() -> TestResult {
    let site = Site::new("bibliotheque-bruitages")?;
    let runtime = Bounded::new()?;
    let Some((mut shown, _)) = shelved(&site, &runtime, &[])? else {
        return Ok(());
    };
    effects_shown(&mut shown)?;
    assert!(shown.shows("boom"), "le titre du nom manque");
    assert!(shown.shows("downlifter 4"), "une variante manque");
    let from = shown.harness.get_by_label("boom 1").rect().center();
    let voice = lowest(&shown, "voix.wav")?;
    let to = pos2(voice.left() + 80.0, voice.center().y);
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.hover_at(to);
    shown.harness.step();
    shown.harness.drop_at(to);
    shown.harness.step();
    patiently(&mut shown, |shown| {
        laid(
            shown,
            "boom-1.wav",
            Timecode::new(3, 1).unwrap_or(Timecode::ZERO),
        )
    })?;
    Ok(())
}

/// Le panneau sur la catégorie Bruitages, rangée par nom.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_sound_effects_are_written_as_a_picture() -> TestResult {
    let site = Site::new("capture-bibliotheque-bruitages")?;
    let runtime = Bounded::new()?;
    let Some((mut shown, painter)) = shelved(&site, &runtime, &[])? else {
        return Ok(());
    };
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    // La police changée déplace les pastilles : le clic attend qu'elles
    // soient reposées.
    for _ in 0..3 {
        shown.harness.step();
    }
    effects_shown(&mut shown)?;
    // Les durées se sondent une à une : boom 4, 2,6 s, en est une des
    // dernières de l'écran.
    shown.until(|shown| shown.shows("0:02"))?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(EFFECTS_PICTURE);
    painter.paint(&shown.harness).save(&path)
}
