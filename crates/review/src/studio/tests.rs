//! L'accueil dans un harnais `egui_kittest`, sa fabrique d'attache
//! remplacée par une qui note chaque choix et ne lance rien : ce que
//! l'accueil fait de ce qu'on tape, dépose ou clique, sans aucun serveur.
//! Un lancement qui aboutit, et la fenêtre qui suit, sont éprouvés sur le
//! vrai serveur (`cmd/svarog-mcp/tests/review/welcome.rs`).

use std::env;
use std::error::Error as StdError;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use egui::accesskit::Role;
use egui::{DroppedFile, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{Launch, Studio};
use crate::client::Link;
use crate::domain::{Cadence, Choice, Draft, Format, ProjectPath, Recent, Start};
use svarog_timeline::Timecode;

use crate::domain::Reel;
use crate::window::{Course, Feed, Player, Reveal};

type TestResult = Result<(), Box<dyn StdError>>;

/// Ce que la fabrique de l'épreuve dit de chaque lancement.
const UNLAUNCHED: &str = "lancer svarog-mcp : programme introuvable";

/// La fabrique de l'épreuve : elle note chaque choix, et ne lance rien.
#[derive(Debug, Clone, Default)]
struct Noting(Arc<Mutex<Vec<Choice>>>);

impl Noting {
    /// Chaque choix remis, dans l'ordre.
    fn launched(&self) -> Vec<Choice> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Launch for Noting {
    type Error = &'static str;

    fn launch(&mut self, choice: &Choice) -> Result<Link, Self::Error> {
        let mut launched = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        launched.push(choice.clone());
        Err(UNLAUNCHED)
    }
}

/// Le gestionnaire de fichiers de l'épreuve : aucune fenêtre ne s'y ouvre,
/// aucune fabrique ne lançant rien.
#[derive(Debug)]
struct Nowhere;

impl Reveal for Nowhere {
    fn reveal(&self, _folder: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

// Le lecteur de l'épreuve, nulle part aussi : aucun projet ne s'y lit.
impl Player for Nowhere {
    fn play(&self, _reel: &Reel, _from: Timecode, _course: Course) -> io::Result<Feed> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Un fichier déposé sur la fenêtre, tel qu'eframe le remet : son chemin.
#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("jamais lu".to_owned())
    }
}

type Shown = Harness<'static, Studio<Noting>>;

/// L'accueil dans son harnais, `recents` en liste, sa première image
/// jouée.
fn shown(recents: Vec<ProjectPath>, launcher: Noting) -> Shown {
    let start = Start {
        recents: recents.into_iter().map(Recent::from).collect(),
        ..Start::default()
    };
    let studio = Studio::new(start, launcher, Arc::new(Nowhere), Arc::new(Nowhere));
    let show = |ui: &mut egui::Ui, studio: &mut Studio<Noting>| studio.ui(ui);
    let mut harness = Harness::builder()
        .with_size(vec2(1_000.0, 800.0))
        .build_ui_state(show, studio);
    harness.step();
    harness
}

/// `text` tapé dans le champ que `label` nomme.
fn type_in(harness: &mut Shown, label: &str, text: &str) {
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .focus();
    harness.step();
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    harness.step();
}

/// Un dossier absolu sur les trois OS, qu'aucune épreuve ne crée.
fn folder() -> PathBuf {
    env::temp_dir().join("Vidéos")
}

/// La mutation qu'il tue : tout fichier déposé pris pour un projet.
#[test]
fn a_dropped_file_that_is_not_a_project_launches_nothing_and_says_why() {
    let launcher = Noting::default();
    let mut harness = shown(Vec::new(), launcher.clone());
    let clip = folder().join("plan1.mp4");
    let dropped = Arc::new(Dropped(clip.clone()));
    harness.input_mut().dropped_files.push(dropped);
    harness.step();
    harness.step();
    assert_eq!(launcher.launched(), []);
    let said = format!("pas un fichier .svarog : {}", clip.display());
    assert!(
        harness.query_by_label(&said).is_some(),
        "{:?}",
        harness.root()
    );
}

/// Le fichier tapé part à la fabrique ; un lancement qu'elle refuse se dit
/// tel qu'elle l'écrit, et l'accueil reste.
///
/// La mutation qu'il tue : le refus de la fabrique jamais dit.
#[test]
fn a_launch_that_fails_is_said_as_written_and_the_welcome_stays() -> TestResult {
    let launcher = Noting::default();
    let mut harness = shown(Vec::new(), launcher.clone());
    harness.get_by_label("Ouvrir un projet").click();
    harness.step();
    let file = folder().join("Essai.svarog");
    type_in(
        &mut harness,
        "Fichier",
        file.to_str().ok_or("chemin hors UTF-8")?,
    );
    harness
        .get_by_role_and_label(Role::Button, "Ouvrir")
        .click();
    harness.step();
    harness.step();
    assert_eq!(launcher.launched(), [Choice::Open(ProjectPath::new(file)?)]);
    assert!(
        harness.query_by_label(UNLAUNCHED).is_some(),
        "{:?}",
        harness.root()
    );
    assert!(harness.query_by_label("Nouveau projet").is_some());
    Ok(())
}

/// La mutation qu'il tue : un récent montré qu'un clic ne rouvre pas.
#[test]
fn a_recent_project_opens_with_a_click_on_its_name() -> TestResult {
    let launcher = Noting::default();
    let recent = ProjectPath::new(folder().join("Essai.svarog"))?;
    let mut harness = shown(vec![recent.clone()], launcher.clone());
    harness.get_by_label("Essai").click();
    harness.step();
    assert_eq!(launcher.launched(), [Choice::Open(recent)]);
    Ok(())
}

/// Le nom et le dossier tapés, 9:16 et 30 i/s choisis : « Créer » remet à
/// la fabrique le projet neuf tel qu'on l'a décrit.
///
/// La mutation qu'il tue : le cadre choisi oublié, le projet créé en 16:9.
#[test]
fn creer_hands_the_launcher_the_new_project_as_chosen() -> TestResult {
    let launcher = Noting::default();
    let mut harness = shown(Vec::new(), launcher.clone());
    type_in(&mut harness, "Nom", "Essai");
    type_in(
        &mut harness,
        "Dossier",
        folder().to_str().ok_or("hors UTF-8")?,
    );
    for label in [
        "TikTok · Reels · Shorts · 9:16 · 1080 × 1920",
        "30 i/s",
        "Créer",
    ] {
        harness.get_by_label(label).click();
        harness.step();
    }
    let expected = Choice::Create {
        path: ProjectPath::new(folder().join("Essai.svarog"))?,
        draft: Draft {
            name: "Essai".to_owned(),
            format: Format::Portrait,
            cadence: Cadence::Fps30,
        },
    };
    assert_eq!(launcher.launched(), [expected]);
    Ok(())
}
