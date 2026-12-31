//! L'image de la vue Analyse de Diffusion (SV-437), sur un faux Buffer
//! riche : six comptes de quatre niches sur cinq réseaux, 90 jours de
//! posts dont les textes portent des accroches du catalogue, des heures
//! qui comptent, un format qui monte ces deux dernières semaines, un compte
//! dont l'ordinaire change (SV-461), et des étiquettes rendues par
//! l'agent. Ce que `just capture` écrit dans `target/captures/`, en grande
//! fenêtre et en 1280 × 720 ; puis un
//! export de `TikTok` glissé sur la vue (SV-440), et ceux de `YouTube` et
//! d'Instagram pour la carte de l'accroche (SV-460).

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{
    Accounts, Analytics, BufferKeys, Catalog, Converter, Pages, Places, Relay, SiteConfig, Stash,
    SystemFont, Tabs, TabsConfig, Trust,
};

#[path = "capture_analysis/exports.rs"]
mod exports;
#[path = "capture_analysis/rich.rs"]
pub(super) mod rich;
#[path = "capture_analysis/seeded.rs"]
mod seeded;

use rich::{ACCOUNTS, Nobody, Rich, Site, now, reply, tick};

use super::Bounded;
use super::capture_tabs::Forgets;
use super::paint::Painter;

/// Les tailles de fenêtre capturées, et le suffixe de leurs images.
const SCREENS: [([f32; 2], &str); 2] = [([1600.0, 900.0], ""), ([1280.0, 720.0], "-1280")];

/// Le dossier de l'analyse de la capture.
pub(super) fn folder() -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-capture-analyse-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("cache"))?;
    Ok(dir)
}

/// L'Analyse ouverte sur le faux Buffer, en `size`, gardant ce qu'elle voit
/// dans `stash`, et son peintre.
pub(super) fn shown(
    runtime: &Bounded,
    size: [f32; 2],
    dir: &Path,
    stash: Box<dyn Stash>,
) -> Result<(Harness<'static, Tabs>, Painter), Box<dyn StdError>> {
    let handle = runtime.runtime()?.handle().clone();
    let relay = Relay::new(handle, Arc::new(Rich), Arc::new(Nobody), now);
    let keys = BufferKeys::read(br#"{"keys":["cle-de-capture"]}"#);
    let pages = Pages {
        accounts: Accounts::new(relay.clone(), Arc::new(Site), SiteConfig::default()),
        analytics: Analytics::new(keys, relay),
        converter: Converter::default(),
        extensions: Catalog::new("/nonexistent/extensions".into(), Trust::default()),
        stash,
        places: Places {
            cache: dir.join("cache"),
            config: dir.join("donnees"),
        },
    };
    let painter = Painter::default();
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |ui| {
            egui::CentralPanel::default().show(ui, |ui| ui.label("écran de montage"));
            None
        });
    };
    let mut harness = Harness::builder()
        .with_size(vec2(size[0], size[1]))
        .renderer(painter.clone())
        .build_ui_state(show, Tabs::new(TabsConfig::default(), pages));
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    harness.step();
    harness.get_by_label("Diffusion").click();
    harness.step();
    harness.get_by_label("Analyse").click();
    settle(&mut harness);
    Ok((harness, painter))
}

/// L'Analyse ouverte sur le faux Buffer et l'histoire de ses posts : une
/// première fenêtre écrit le fichier de Diffusion, l'histoire s'y ajoute,
/// la seconde le relit (SV-459).
fn lived(
    runtime: &Bounded,
    size: [f32; 2],
    dir: &Path,
) -> Result<(Harness<'static, Tabs>, Painter), Box<dyn StdError>> {
    let jar = seeded::Jar::default();
    drop(shown(runtime, size, dir, Box::new(jar.clone()))?);
    jar.lived(now())?;
    shown(runtime, size, dir, Box::new(jar))
}

/// Dessine jusqu'à ce que la relève soit rentrée.
fn settle(harness: &mut Harness<'_, Tabs>) {
    for _ in 0..300 {
        harness.step();
        if harness.query_by_label("Relève en cours…").is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    steps(harness);
}

fn steps(harness: &mut Harness<'_, Tabs>) {
    for _ in 0..3 {
        harness.step();
    }
}

/// Clique `label` après l'avoir fait venir dans la vue.
pub(super) fn press(harness: &mut Harness<'_, Tabs>, role: Role, label: &str) {
    harness.get_by_role_and_label(role, label).scroll_to_me();
    steps(harness);
    harness.get_by_role_and_label(role, label).click();
    steps(harness);
}

/// Donne à chaque compte sa niche, de haut en bas.
fn niches(harness: &mut Harness<'_, Tabs>) {
    for (_, _, _, niche, ..) in ACCOUNTS {
        let combo = harness
            .get_all_by_role(Role::ComboBox)
            .find(|node| node.value().as_deref() == Some("Aucune"));
        let Some(combo) = combo else {
            return;
        };
        combo.scroll_to_me();
        steps(harness);
        let combo = harness
            .get_all_by_role(Role::ComboBox)
            .find(|node| node.value().as_deref() == Some("Aucune"));
        if let Some(combo) = combo {
            combo.click();
        }
        steps(harness);
        if let Some(item) = harness.get_all_by_label(niche).last() {
            item.click();
        }
        steps(harness);
    }
}

/// Étiquette par l'agent : le lot écrit, la réponse posée, relue.
fn labelled(harness: &mut Harness<'_, Tabs>, dir: &Path) -> Result<(), Box<dyn StdError>> {
    niches(harness);
    press(harness, Role::Button, "Faire étiqueter par l'agent");
    fs::write(dir.join("cache").join("etiquettes.json"), reply())?;
    press(harness, Role::Button, "Relire les étiquettes de l'agent");
    Ok(())
}

/// Six relèves, une heure d'écart chacune, depuis la Vue d'ensemble :
/// l'histoire du post tout neuf se dessine.
fn surveys(harness: &mut Harness<'_, Tabs>) {
    view(harness, "Vue d'ensemble");
    for _ in 0..6 {
        tick(false);
        press(harness, Role::Button, "Actualiser");
        for _ in 0..300 {
            harness.step();
            if harness.query_by_label_contains("mise à jour…").is_none() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    view(harness, "Analyse");
}

/// Choisit la vue `name` de Diffusion, en haut de la page.
fn view(harness: &mut Harness<'_, Tabs>, name: &str) {
    harness.get_by_label(name).scroll_to_me();
    steps(harness);
    harness.get_by_label(name).click();
    steps(harness);
}

/// Fait venir `label` dans la vue, puis dessine.
pub(super) fn reach(harness: &mut Harness<'_, Tabs>, label: &str) {
    harness.get_by_label(label).scroll_to_me();
    steps(harness);
}

pub(super) fn save(
    painter: &Painter,
    harness: &Harness<'_, Tabs>,
    name: &str,
    suffix: &str,
) -> Result<(), Box<dyn StdError>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join(format!("../../target/captures/{name}{suffix}.png"));
    painter.paint(harness).save(&path)
}

/// Ouvre le premier post du tableau qui pose la question.
fn open_first(harness: &mut Harness<'_, Tabs>) {
    // Le tableau coupe le texte à 48 caractères.
    let shown: String = rich::TEXTS[0].0.chars().take(48).collect();
    if let Some(node) = harness.get_all_by_label(&shown).next() {
        node.scroll_to_me();
    }
    steps(harness);
    if let Some(node) = harness.get_all_by_label(&shown).next() {
        node.click();
    }
    steps(harness);
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_analysis_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    for (size, suffix) in SCREENS {
        let runtime = Bounded::new()?;
        let dir = folder()?;
        tick(true);
        let (mut harness, painter) = lived(&runtime, size, &dir)?;
        labelled(&mut harness, &dir)?;
        surveys(&mut harness);
        view(&mut harness, "Vue d'ensemble");
        reach(&mut harness, "Posts qui démarrent");
        save(&painter, &harness, "diffusion-ensemble-demarrage", suffix)?;
        reach(&mut harness, "Courbe : Vues par jour");
        save(&painter, &harness, "diffusion-ensemble-rupture", suffix)?;
        view(&mut harness, "Analyse");
        reach(&mut harness, "Ce qui marche dans tes posts");
        save(&painter, &harness, "diffusion-analyse", suffix)?;
        reach(&mut harness, "Ce qui a changé");
        save(&painter, &harness, "diffusion-analyse-ruptures", suffix)?;
        reach(&mut harness, "Prévisions précoces");
        save(&painter, &harness, "diffusion-analyse-previsions", suffix)?;
        // Le rapport pour l'agent, posé à côté des images pour qu'on le lise.
        press(&mut harness, Role::Button, "Rapport pour l'agent");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let report = root.join("../../target/captures/rapport-analyse.md");
        fs::copy(dir.join("cache").join("rapport-analyse.md"), report)?;
        reach(&mut harness, "Grille des créneaux");
        save(&painter, &harness, "diffusion-analyse-creneaux", suffix)?;
        open_first(&mut harness);
        reach(&mut harness, "Prévision à J+7");
        save(&painter, &harness, "diffusion-analyse-post", suffix)?;
        reach(&mut harness, "Niche des comptes");
        save(&painter, &harness, "diffusion-analyse-etiquettes", suffix)?;
        fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

/// Glisse le fichier `file` sur la vue.
fn dropped(harness: &mut Harness<'_, Tabs>, file: PathBuf) {
    let file: Arc<dyn egui::DroppedFile + Send + Sync> = Arc::new(exports::Dropped(file));
    harness.input_mut().dropped_files.push(file);
    steps(harness);
}

/// Les statistiques des réseaux (SV-440) : la liste des lignes d'un
/// export sans post, puis la fiche d'un post qu'il enrichit.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_network_exports_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    for (size, suffix) in SCREENS {
        let runtime = Bounded::new()?;
        let dir = folder()?;
        tick(true);
        let (mut harness, painter) = shown(&runtime, size, &dir, Box::new(Forgets))?;
        dropped(&mut harness, exports::tiktok(&dir)?);
        reach(&mut harness, "Lignes sans post");
        save(&painter, &harness, "diffusion-analyse-export", suffix)?;
        open_first(&mut harness);
        reach(&mut harness, "Statistiques du réseau");
        save(&painter, &harness, "diffusion-analyse-post-export", suffix)?;
        // Puis `YouTube` et Instagram : le % vu à durée égale et la part
        // restée après l'accroche (SV-460).
        dropped(&mut harness, exports::youtube(&dir)?);
        dropped(&mut harness, exports::instagram(&dir)?);
        reach(&mut harness, "L'accroche et la rétention");
        save(&painter, &harness, "diffusion-analyse-accroche", suffix)?;
        fs::remove_dir_all(&dir)?;
    }
    Ok(())
}
