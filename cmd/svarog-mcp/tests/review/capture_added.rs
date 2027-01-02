//! L'image de la carte « Effets d'extension » (SV-510) : l'exemple Rétro
//! copié dans le dossier des données du serveur et activé, plan1 choisi,
//! le grain et le voile coloré ajoutés depuis l'inspecteur, la force du
//! grain tapée ; chaque geste écrit par le vrai serveur, qui le juge
//! contre le manifeste, puis le moniteur qui rend le montage ainsi réglé.
//! Ce que `just capture` écrit dans `target/captures/effets-extension.png`
//! et `effets-extension-1280.png`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Id, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_review::{Bench, Session, SystemFont, Trust, scan};

use super::capture_transform::{choose_clip, shots};
use super::example::Asleep;
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

const LARGE: &str = "../../target/captures/effets-extension.png";
const SMALL: &str = "../../target/captures/effets-extension-1280.png";

/// Les cartes repliées pour que celle des effets d'extension se voie sans
/// défiler : le repli tient au titre, comme on range un panneau.
const FOLDED: [&str; 11] = [
    "Clip",
    "Audio",
    "Transformation",
    "Couleur",
    "Effets",
    "Incrustation",
    "Masque",
    "Mouvement",
    "Stabilisation",
    "Effets audio",
    "Temps",
];

/// Le dossier des données de `site`, l'exemple Rétro posé et activé.
fn data(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let data = site.dir.join("donnees");
    let retro = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions/retro");
    let into = data.join("extensions").join("retro");
    fs::create_dir_all(&into)?;
    for file in ["extension.toml", "README.md"] {
        fs::copy(retro.join(file), into.join(file))?;
    }
    let mut trust = Trust::default();
    for found in scan(&data.join("extensions")) {
        trust.set(&found, true);
    }
    fs::write(data.join("extensions.json"), trust.write()?)?;
    Ok(data)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_extension_effects_card_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-effets-extension")?;
    if !montage::write(&site, "capture-effets-extension")? {
        return Ok(());
    }
    let data = data(&site)?;
    let mut server = site.server();
    server.env("SVAROG_DATA_DIR", &data);
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, server, &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    extended(&mut shown, &runtime, &data)?;
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows("Effets d'extension"))?;
    for effect in ["Grain · Rétro", "Voile coloré · Rétro"] {
        if let Err(error) = add(&mut shown, effect) {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"));
            painter.paint(&shown.harness).save(&root.join(LARGE))?;
            return Err(error);
        }
    }
    typed(&mut shown, "Force", "60")?;
    let before = shots(&shown);
    patiently(&mut shown, |shown| shots(shown) > before)?;
    answered(&mut shown)?;
    shown.harness.run_steps(4);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    unrolled(&mut shown);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}

/// Les extensions actives de `data` données à la fenêtre, comme le
/// binaire le fait à l'ouverture d'un projet ; les autres cartes repliées.
/// Une extension qui n'apporte que des effets ne lance rien : la session
/// reste vide.
pub(super) fn extended(
    shown: &mut Shown,
    runtime: &Bounded,
    data: &Path,
) -> Result<(), Box<dyn StdError>> {
    let actives = scan(&data.join("extensions"));
    let session = Session {
        server: String::new(),
        token: None,
        project: String::new(),
    };
    let wake: Arc<dyn svarog_review::Wake> = Arc::new(Asleep);
    let journals = data.join("journaux");
    let bench = Bench::start(
        runtime.runtime()?.handle(),
        actives,
        &journals,
        (session, wake),
    );
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.extend(bench);
    shown.harness.ctx.data_mut(|memory| {
        for title in FOLDED {
            memory.insert_temp(Id::new(("inspecteur-section", title)), false);
        }
    });
    Ok(())
}

/// L'effet `label` choisi dans « Ajouter un effet », puis la réponse.
pub(super) fn add(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    answered(shown)?;
    shown.harness.get_by_label("Ajouter un effet").click();
    shown.harness.run_steps(2);
    let item = shown.harness.query_by_label(label);
    item.ok_or_else(|| format!("« {label} » non offert"))?
        .click();
    shown.harness.step();
    answered(shown)?;
    patiently(shown, |shown| {
        shown.shows(label.split(" · ").next().unwrap_or(label))
    })
}

/// `text` tapé dans le champ `label`, validé d'Entrée, puis la réponse.
pub(super) fn typed(shown: &mut Shown, label: &str, text: &str) -> Result<(), Box<dyn StdError>> {
    answered(shown)?;
    let field = shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.accesskit_node().role() == egui::accesskit::Role::TextInput);
    field
        .ok_or_else(|| format!("pas de champ « {label} »"))?
        .click();
    shown.harness.step();
    for _ in 0..4 {
        shown.harness.key_press(egui::Key::Backspace);
    }
    let field = shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.accesskit_node().role() == egui::accesskit::Role::TextInput);
    field.ok_or("champ perdu")?.type_text(text);
    shown.harness.step();
    shown.harness.key_press(egui::Key::Enter);
    shown.harness.step();
    answered(shown)
}

/// L'inspecteur défilé jusqu'à la carte, qu'un écran de 720 points ne
/// montre pas entière sous les autres. La molette tourne sur l'en-tête
/// « Clip », en haut : celui de la carte est sous le bas de l'écran, où
/// elle ne ferait rien défiler. Le défilement fait passer les curseurs
/// de la carte sous le pointeur, qui n'en règlent aucun (SV-544).
pub(super) fn unrolled(shown: &mut Shown) {
    if let Some(head) = shown.harness.query_by_label("Clip") {
        head.hover();
    }
    shown.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -600.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    shown.harness.run_steps(8);
}
