//! La fenêtre dans un harnais `egui_kittest`, attachée à son propre
//! `svarog-mcp` lancé en enfant sur le projet d'un [`Site`], ou jointe au
//! serveur partagé (`shared.rs`) : ce que les épreuves de la fenêtre
//! partagent.

// Piège : chargé par `#[path]`, ce fichier cherche ses modules à côté de
// lui, dans `review/`, et non dans `review/shown/`.
mod folders;

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use egui::{ViewportCommand, ViewportId};
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, HarnessBuilder};
use svarog_review::{
    ChildServer, FfmpegPlayer, HttpServer, Link, ProjectPath, Review, Speaker, Window,
    attach_child, attach_http,
};

pub use folders::{Folders, listing};

use super::{Bell, Bounded, PATIENCE, Site};

/// La durée d'une image du harnais : soixante-quatre font une seconde
/// exacte, que l'horloge d'egui, un `f64`, compte sans reste.
pub const FRAME: f32 = 1.0 / 64.0;

/// La fenêtre dans son harnais, la sonnette que son client tire à chaque
/// réponse, le pid de son serveur s'il l'a lancé, et son gestionnaire de
/// fichiers.
pub struct Shown {
    pub harness: Harness<'static, Option<Window>>,
    pub rings: Receiver<()>,
    pub pid: Option<u32>,
    pub folders: Arc<Folders>,
    /// Le son que le lecteur de la fenêtre a joué (SV-366) : son
    /// haut-parleur est un `ffmpeg` qui écrit ici le PCM qu'il reçoit.
    pub heard: PathBuf,
}

impl Shown {
    /// Le journal du serveur de la fenêtre, à côté de la racine.
    pub const JOURNAL: &str = "fenetre.log";

    /// La fenêtre sur le projet de `site`, attachée sur `runtime` à un
    /// serveur qui journalise dans [`Shown::JOURNAL`].
    pub fn open(site: &Site, runtime: &Bounded) -> Result<Self, Box<dyn StdError>> {
        Self::attach(site, site.server(), runtime)
    }

    /// La fenêtre sur le projet de `site`, attachée sur `runtime` au
    /// serveur que `command` lance.
    pub fn attach(
        site: &Site,
        command: Command,
        runtime: &Bounded,
    ) -> Result<Self, Box<dyn StdError>> {
        Self::built(site, command, runtime, Harness::builder())
    }

    /// La fenêtre sur le projet de `site`, attachée sur `runtime` au
    /// serveur que `command` lance, dans le harnais que `builder` décrit :
    /// sa taille, et qui reçoit ses textures (`paint.rs`).
    pub fn built(
        site: &Site,
        command: Command,
        runtime: &Bounded,
        builder: HarnessBuilder<Option<Window>>,
    ) -> Result<Self, Box<dyn StdError>> {
        let (bell, rings) = mpsc::channel();
        let server = ChildServer {
            command,
            journal: File::create(site.dir.join(Self::JOURNAL))?,
            project: ProjectPath::new(site.project())?,
            held: false,
            patience: PATIENCE,
        };
        let spawned = attach_child(runtime.runtime()?.handle(), server, Bell(bell))?;
        let pid = spawned.pid.ok_or("pid du serveur inconnu")?;
        Ok(Self::framed(builder, spawned.link, rings, Some(pid)))
    }

    /// La fenêtre sur le projet de `site`, servi en HTTP comme pour les
    /// extensions (SV-408), dans le harnais que `builder` décrit ; et la
    /// session où une extension monte.
    pub fn served(
        site: &Site,
        runtime: &Bounded,
        builder: HarnessBuilder<Option<Window>>,
    ) -> Result<(Self, svarog_review::Session), Box<dyn StdError>> {
        let (bell, rings) = mpsc::channel();
        let served = super::example::served(site)?;
        let attached =
            svarog_review::attach_served(runtime.runtime()?.handle(), served, Bell(bell))?;
        let shown = Self::framed(builder, attached.link, rings, None);
        Ok((shown, attached.session))
    }

    /// La fenêtre jointe sur `runtime` au serveur partagé `server`.
    pub fn joined(server: HttpServer, runtime: &Bounded) -> Result<Self, Box<dyn StdError>> {
        Self::joined_in(server, runtime, Harness::builder())
    }

    /// La fenêtre jointe sur `runtime` au serveur partagé `server`, dans le
    /// harnais que `builder` décrit.
    pub fn joined_in(
        server: HttpServer,
        runtime: &Bounded,
        builder: HarnessBuilder<Option<Window>>,
    ) -> Result<Self, Box<dyn StdError>> {
        let (bell, rings) = mpsc::channel();
        let link = attach_http(runtime.runtime()?.handle(), server, Bell(bell))?;
        Ok(Self::framed(builder, link, rings, None))
    }

    /// La fenêtre attachée par `link`, dans le harnais neuf que `builder`
    /// décrit.
    fn framed(
        builder: HarnessBuilder<Option<Window>>,
        link: Link,
        rings: Receiver<()>,
        pid: Option<u32>,
    ) -> Self {
        // Le harnais joue ses premières images dès sa construction, et
        // leurs commandes ne se relisent plus. La fenêtre n'y entre
        // qu'après : chacune de ses images est une image que l'épreuve lit.
        let mut harness = builder.with_step_dt(FRAME).build_ui_state(show, None);
        let folders = Arc::new(Folders::default());
        let heard = heard();
        let speaker = Speaker::new(
            PathBuf::from("ffmpeg"),
            [
                "-y", "-v", "error", "-f", "s16le", "-ar", "48000", "-ac", "2",
            ]
            .into_iter()
            .chain(["-i", "pipe:0", "-c", "copy", "-f", "s16le"])
            .map(OsString::from)
            .chain([heard.clone().into_os_string()])
            .collect(),
        );
        let player = Arc::new(FfmpegPlayer::new(PathBuf::from("ffmpeg"), speaker));
        let window = Window::new(Review::new(), link, Arc::clone(&folders) as _, player);
        *harness.state_mut() = Some(window);
        Self {
            harness,
            rings,
            pid,
            folders,
            heard,
        }
    }

    /// Une image à chaque réponse, jusqu'à ce que `label` soit montré ;
    /// rend les titres que la fenêtre a demandés en chemin.
    pub fn until_shown(&mut self, label: &str) -> Result<Vec<String>, Box<dyn StdError>> {
        let mut titles = Vec::new();
        loop {
            self.harness.step();
            titles.extend(self.titles());
            if self.shows(label) {
                return Ok(titles);
            }
            // L'arbre dit ce que la fenêtre montrait à la place.
            self.rings
                .recv_timeout(PATIENCE)
                .map_err(|_| format!("« {label} » jamais montré : {:?}", self.harness.root()))?;
        }
    }

    pub fn shows(&self, label: &str) -> bool {
        self.harness.query_by_label(label).is_some()
    }

    /// Une image par réveil, et au plus une image de temps entre deux,
    /// jusqu'à ce que `done` soit vrai de la fenêtre. Ce qu'elle relit
    /// d'elle-même attend son rythme, compté sur l'horloge d'egui : sans
    /// réponse qui la réveille, seules des images l'avancent.
    pub fn until(&mut self, done: impl Fn(&Self) -> bool) -> Result<(), Box<dyn StdError>> {
        self.until_within(PATIENCE, done)
    }

    /// Le même, plus de `patience` : un rendu entier (SV-352).
    pub fn until_within(
        &mut self,
        patience: Duration,
        done: impl Fn(&Self) -> bool,
    ) -> Result<(), Box<dyn StdError>> {
        let deadline = Instant::now() + patience;
        loop {
            self.harness.step();
            if done(self) {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(format!("jamais vu : {:?}", self.harness.root()).into());
            }
            // Un réveil, ou l'image suivante au bout d'une image : l'un et
            // l'autre font jouer une image de plus.
            let _ = self.rings.recv_timeout(Duration::from_secs_f32(FRAME));
        }
    }

    /// Les titres que la dernière image a demandés à la fenêtre native.
    fn titles(&self) -> Vec<String> {
        let commands = self
            .harness
            .output()
            .viewport_output
            .get(&ViewportId::ROOT)
            .map(|viewport| viewport.commands.as_slice())
            .unwrap_or_default();
        commands
            .iter()
            .filter_map(|command| match command {
                ViewportCommand::Title(title) => Some(title.clone()),
                _ => None,
            })
            .collect()
    }
}

/// Un fichier à soi pour le son d'une fenêtre, sous la cible : chaque
/// fenêtre de l'épreuve a le sien.
fn heard() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let rank = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("son-{}-{rank}.pcm", std::process::id());
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// Une image de la fenêtre, une fois qu'elle est dans le harnais.
fn show(ui: &mut egui::Ui, window: &mut Option<Window>) {
    if let Some(window) = window {
        window.ui(ui);
    }
}
