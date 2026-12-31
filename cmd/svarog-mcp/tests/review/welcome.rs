//! L'accueil contre le vrai serveur (SV-355) : la fenêtre lancée sans
//! projet crée un projet que son serveur écrit, ou ouvre celui qu'on dépose
//! sur elle, et sa timeline se montre ; elle ne remplace pas le projet que
//! l'agent écrit au même chemin. La fabrique d'attache est celle du
//! binaire, au programme et au répertoire près : le `svarog-mcp` des
//! épreuves, avec pour racine le dossier du projet choisi
//! (`cmd/svarog-review/src/launcher.rs`). Chaque attendu vient d'une
//! seconde session, jamais de la fenêtre.

use std::error::Error as StdError;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use egui::DroppedFile;
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, HarnessBuilder};
use serde_json::{Value, json};
use svarog_review::{
    ChildServer, Choice, FfmpegPlayer, Launch, Link, Speaker, Start, Studio, attach_child,
};
use tokio::runtime::Handle;

use super::author::Author;
use super::shown::{FRAME, Folders, Shown};
use super::{Bell, Bounded, PATIENCE, Site, TestResult, drawing, montage, oracle};

/// La fabrique d'attache des épreuves : le vrai `svarog-mcp`, borné au
/// dossier du projet choisi, son cache et son journal dans le site.
pub struct Launcher {
    dir: PathBuf,
    runtime: Handle,
    bell: Sender<()>,
}

impl Launch for Launcher {
    type Error = Box<dyn StdError>;

    fn launch(&mut self, choice: &Choice) -> Result<Link, Self::Error> {
        let project = choice.path();
        let mut command = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"));
        command
            .arg("--root")
            .arg(project.folder())
            .env("SVAROG_CACHE_DIR", self.dir.join("cache"));
        let server = ChildServer {
            command,
            journal: File::create(self.dir.join(Shown::JOURNAL))?,
            project: project.clone(),
            held: false,
            patience: PATIENCE,
        };
        Ok(attach_child(&self.runtime, server, Bell(self.bell.clone()))?.link)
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

/// L'accueil dans son harnais, et la sonnette que le client de sa fenêtre
/// tire à chaque réponse.
pub struct Welcomed {
    pub harness: Harness<'static, Studio<Launcher>>,
    rings: Receiver<()>,
}

impl Welcomed {
    /// L'accueil de `start`, dans le harnais que `builder` décrit,
    /// sa première image jouée ; sa fabrique lance ses serveurs sur
    /// `runtime`, et les fait journaliser sous le site.
    pub fn open(
        site: &Site,
        runtime: &Bounded,
        start: Start,
        builder: HarnessBuilder<Studio<Launcher>>,
    ) -> Result<Self, Box<dyn StdError>> {
        let (bell, rings) = mpsc::channel();
        let launcher = Launcher {
            dir: site.dir.clone(),
            runtime: runtime.runtime()?.handle().clone(),
            bell,
        };
        let show = |ui: &mut egui::Ui, studio: &mut Studio<Launcher>| studio.ui(ui);
        // Aucune lecture n'y part : le lecteur du poste, jamais appelé.
        let player = FfmpegPlayer::new(PathBuf::from("ffmpeg"), Speaker::ffplay("ffplay".into()));
        let studio = Studio::new(
            start,
            launcher,
            Arc::new(Folders::default()),
            Arc::new(player),
        );
        let mut harness = builder.with_step_dt(FRAME).build_ui_state(show, studio);
        harness.step();
        Ok(Self { harness, rings })
    }

    /// `text` tapé dans le champ que `label` nomme.
    fn type_in(&mut self, label: &str, text: &str) {
        self.harness.get_by_label(label).focus();
        self.harness.step();
        self.harness.get_by_label(label).type_text(text);
        self.harness.step();
    }

    /// Le projet neuf « Portrait » dans `folder`, 9:16 à 30 i/s, créé d'un
    /// clic sur `Créer`.
    fn create_portrait(&mut self, folder: &Path) -> TestResult {
        let portrait = ["TikTok · Reels · Shorts · 9:16 · 1080 × 1920", "30 i/s"];
        self.create(folder, "Portrait", portrait)
    }

    /// Le projet neuf `name` dans `folder`, au préréglage et à la cadence
    /// de `chosen`, créé d'un clic sur `Créer`.
    fn create(&mut self, folder: &Path, name: &str, chosen: [&str; 2]) -> TestResult {
        self.type_in("Nom", name);
        self.type_in("Dossier", folder.to_str().ok_or("dossier hors UTF-8")?);
        for label in chosen.into_iter().chain(["Créer"]) {
            self.harness.get_by_label(label).click();
            self.harness.step();
        }
        Ok(())
    }

    /// Une image à chaque réponse, jusqu'à ce que `label` soit montré.
    fn until_shown(&mut self, label: &str) -> TestResult {
        loop {
            self.harness.step();
            if self.harness.query_by_label(label).is_some() {
                return Ok(());
            }
            // L'arbre dit ce que la fenêtre montrait à la place.
            self.rings
                .recv_timeout(PATIENCE)
                .map_err(|_| format!("« {label} » jamais montré : {:?}", self.harness.root()))?;
        }
    }
}

/// Le résumé de la première page de `timeline_inspect` que rend du projet
/// `project` une seconde session, qui l'ouvre puis le ferme.
fn summary(site: &Site, project: &Path) -> Result<Value, Box<dyn StdError>> {
    let mut oracle = Author::start(site, "oracle.log")?;
    let path = project.to_str().ok_or("chemin hors UTF-8")?;
    oracle.call("project_open", &json!({ "path": path }))?;
    let page = oracle.call("timeline_inspect", &json!({ "limit": 100 }))?;
    oracle.call("project_close", &json!({}))?;
    oracle.finish()?;
    Ok(page)
}

/// LE CRITÈRE de la création : la fenêtre lancée sans argument crée un
/// projet 9:16 à 30 i/s, que son serveur écrit puis relit ; une seconde
/// session lit dans le fichier sa résolution et sa cadence.
///
/// La mutation qu'elle tue, dans `crates/review/src/studio.rs` : le projet
/// neuf lancé sans être créé, sa lecture ne trouvant aucun fichier.
#[test]
fn the_welcome_creates_a_9_16_project_at_30_that_a_second_session_reads() -> TestResult {
    let site = Site::new("accueil-nouveau")?;
    let runtime = Bounded::new()?;
    let mut welcomed = Welcomed::open(&site, &runtime, Start::default(), Harness::builder())?;
    welcomed.create_portrait(&site.root)?;
    welcomed.until_shown("1080 × 1920")?;
    let read = summary(&site, &site.root.join("Portrait.svarog"))?;
    assert_eq!(read["resolution"], json!({ "width": 1080, "height": 1920 }));
    assert_eq!(read["frame_rate"], "30/1");
    assert!(welcomed.harness.query_by_label("30 i/s").is_some());
    Ok(())
}

/// Les cadres et la cadence de SV-415 passent jusqu'au fichier : un projet
/// Instagram 4:5 à 60 i/s, relu par une seconde session.
///
/// La mutation qu'elle tue : un cadre de l'accueil que `project_new`
/// refuserait ou écrirait autrement.
#[test]
fn the_welcome_creates_a_4_5_project_at_60_that_a_second_session_reads() -> TestResult {
    let site = Site::new("accueil-instagram")?;
    let runtime = Bounded::new()?;
    let mut welcomed = Welcomed::open(&site, &runtime, Start::default(), Harness::builder())?;
    let feed = ["Instagram · 4:5 · 1080 × 1350", "60 i/s"];
    welcomed.create(&site.root, "Fil", feed)?;
    welcomed.until_shown("1080 × 1350")?;
    let read = summary(&site, &site.root.join("Fil.svarog"))?;
    assert_eq!(read["resolution"], json!({ "width": 1080, "height": 1350 }));
    assert_eq!(read["frame_rate"], "60/1");
    Ok(())
}

/// Le projet que l'agent écrit au chemin du projet neuf n'est pas
/// remplacé. L'agent tient son verrou : la création de la fenêtre est
/// refusée en `locked`. Il l'écrit en 16:9 à 25 i/s et le ferme ;
/// « Relire » refait la création, qui trouve le fichier et dit « fichier
/// existant ». Une seconde session y relit le projet de l'agent, et aucun
/// `.bak` n'est né d'une sauvegarde.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/create.rs` : le
/// fichier jamais regardé, que `project_save` remplace.
#[test]
fn relire_after_a_locked_creation_keeps_the_project_the_agent_wrote() -> TestResult {
    let site = Site::new("accueil-verrou")?;
    let file = site.root.join("Portrait.svarog");
    let mut agent = Author::start(&site, "agent-verrou.log")?;
    let created = json!({
        "path": file.to_str().ok_or("chemin hors UTF-8")?,
        "name": "Celui de l'agent",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    agent.call("project_new", &created)?;
    let runtime = Bounded::new()?;
    let mut welcomed = Welcomed::open(&site, &runtime, Start::default(), Harness::builder())?;
    welcomed.create_portrait(&site.root)?;
    welcomed.until_shown("locked")?;
    agent.call("project_save", &json!({}))?;
    agent.call("project_close", &json!({}))?;
    agent.finish()?;
    welcomed.harness.get_by_label("Relire").click();
    welcomed.until_shown("fichier existant")?;
    let read = summary(&site, &file)?;
    assert_eq!(read["resolution"], json!({ "width": 1920, "height": 1080 }));
    assert_eq!(read["frame_rate"], "25/1");
    assert!(!site.root.join("Portrait.svarog.bak").exists());
    Ok(())
}

/// LE CRITÈRE de l'ouverture : le projet de test déposé sur l'accueil
/// s'ouvre, et la vue en montre, champ pour champ, ce qu'une seconde
/// session relit (`view.rs`).
///
/// La mutation qu'elle tue, dans `crates/review/src/window/welcome.rs` :
/// le fichier déposé jamais lu.
#[test]
fn a_project_dropped_on_the_welcome_opens_and_shows_its_timeline() -> TestResult {
    let site = Site::new("accueil-depot")?;
    if !montage::write(&site, "a_project_dropped_on_the_welcome_opens")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut welcomed = Welcomed::open(&site, &runtime, Start::default(), Harness::builder())?;
    let dropped = Arc::new(Dropped(site.project()));
    welcomed.harness.input_mut().dropped_files.push(dropped);
    welcomed.until_shown("Voix")?;
    let drawn = drawing::of_window(&welcomed.harness)?;
    assert_eq!(drawn, oracle::read(&site)?);
    Ok(())
}

/// Fichier › Fermer le projet (SV-418) rend l'accueil, et le serveur de
/// la fenêtre lâche le projet : une seconde session l'ouvre et le relit.
///
/// La mutation qu'elle tue, dans `crates/review/src/studio.rs` : la
/// demande de la fenêtre jamais prise, le projet resté ouvert.
#[test]
fn fermer_le_projet_brings_the_welcome_back_and_frees_the_project() -> TestResult {
    let site = Site::new("accueil-fermer")?;
    let runtime = Bounded::new()?;
    let mut welcomed = Welcomed::open(&site, &runtime, Start::default(), Harness::builder())?;
    welcomed.create_portrait(&site.root)?;
    welcomed.until_shown("1080 × 1920")?;
    welcomed.harness.get_by_label("Fichier").click();
    welcomed.harness.run_steps(2);
    welcomed
        .harness
        .get_by_label("Fermer le projet Ctrl+W")
        .click();
    // Une image pour la demande, une pour l'accueil qui la suit ; aucune
    // réponse n'y sonne.
    welcomed.harness.run_steps(2);
    assert!(welcomed.harness.query_by_label("Nouveau projet").is_some());
    assert!(welcomed.harness.query_by_label("1080 × 1920").is_none());
    let read = summary(&site, &site.root.join("Portrait.svarog"))?;
    assert_eq!(read["resolution"], json!({ "width": 1080, "height": 1920 }));
    Ok(())
}
