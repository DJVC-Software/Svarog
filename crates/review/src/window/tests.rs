//! La fenêtre dans un harnais `egui_kittest`, attachée au serveur bouchon du
//! client (`client/tests/stub.rs`) : ce qu'elle montre se lit dans son
//! arbre d'accessibilité, sans carte graphique ni police. Ce qu'elle
//! dessine de son serveur est dans `drawing.rs`. Les poignées
//! sont dans `gestures.rs`, `fades.rs` et `answers.rs`, menées par
//! `mouse.rs`, et ce qu'un geste tenu retient dans `held.rs` ; la
//! fermeture pendant une écriture, dans `closing.rs` ;
//! « Relire », dans `rereading.rs` ; une lecture d'attache qui voit la
//! timeline bouger, dans `moved.rs` ; le jeton refusé par la porte du
//! serveur partagé, dans `denied.rs` ; ce que la fenêtre relit d'elle-même
//! quand le serveur partagé notifie, et son repli, dans `following.rs` ;
//! les titres, `Titre` et l'inspecteur d'un calque, dans `titles.rs`, ce
//! que ses champs tiennent d'un choix à l'autre, dans `fields.rs`, ce
//! qu'un champ qui tient le clavier garde, dans `typing.rs`, et ce que
//! coupe le clavier quand un widget le tient, dans `focus.rs` ; l'export,
//! dans `export.rs` ; les fichiers déposés sur la fenêtre, dans
//! `importing.rs`, et un média porté de la liste sur une piste, dans
//! `carrying.rs` ; les sous-titres, la rangée et la réplique qu'un clic y
//! choisit, dans `subtitles.rs`, et ce que les champs de son inspecteur
//! écrivent, dans `corrections.rs` ; la lecture du montage, dans
//! `playing.rs` ; le cadre d'un clip pris sur le moniteur, dans
//! `rigging.rs` ; la barre des menus, dans `menus.rs`.

use std::error::Error as StdError;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use egui::{FullOutput, Vec2, ViewportCommand, ViewportId, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use tokio::runtime::Runtime;

use super::Window;
use crate::client::tests::bench::{Bench, PATIENCE, TestResult};
use crate::client::tests::stub::{Answers, Mode, Script, Seeing, Stub};
use crate::domain::{Phase, Review};
use crate::look;

mod abridging;
mod advising;
mod animating;
mod answers;
mod balancing;
mod captioned;
mod carrying;
mod checking;
mod choosing;
mod closing;
mod corrections;
mod covered;
mod cramped;
mod cutting;
mod denied;
mod detached;
mod drawing;
mod dressing;
mod dropping;
mod editing;
mod export;
mod extending;
mod fades;
mod fields;
mod finding;
mod fitting;
mod flocked;
mod focus;
mod folding;
mod following;
mod foreseeing;
mod framing;
mod fusing;
mod gauges;
mod generating;
mod generating_text;
mod gestures;
mod gliding;
mod guiding;
mod heading;
mod held;
mod hushing;
mod idle;
mod importing;
mod inside;
mod keyed;
mod keyframing;
mod lettered;
mod lettering;
mod listing;
mod looking;
mod masked;
mod menus;
mod mixing;
mod monitor;
mod montage;
mod mouse;
mod moved;
mod moving;
mod nesting;
mod networks;
mod nudging;
mod overlaid;
mod passing;
mod playing;
mod playing_held;
mod points;
mod publishing;
mod recipes;
mod rereading;
mod restyling;
mod rigging;
mod rolled;
mod screen;
mod scrolling;
mod selection;
mod shaping;
mod shortcuts;
mod shuttling;
mod sounding;
mod steadying;
mod subtitles;
mod tapes;
mod timing;
mod titles;
mod tracking;
mod transport;
mod tree;
mod typing;
mod unmixed;
mod wheeling;
mod yielding;

use export::Folders;
use tapes::Tapes;
use tree::{named, said, telling};

/// La durée d'une image du harnais : soixante-quatre font une seconde
/// exacte, que l'horloge d'egui, un `f64`, compte sans reste.
const FRAME: f32 = 1.0 / 64.0;

/// La taille du harnais d'`egui_kittest` : l'écran étroit, qui ne montre
/// que la barre et la timeline.
const NARROW: Vec2 = vec2(800.0, 600.0);

/// Un écran assez large pour les médias et l'inspecteur (SV-349).
const WIDE: Vec2 = vec2(1_600.0, 900.0);

/// La famille que le contexte du harnais dit dessiner, celle d'un titre que
/// la fenêtre pose : aucune police n'y est chargée, et seul le rendu la
/// lirait. Aucun poste ne la porte : une famille écrite en dur dans le
/// code, celle d'un poste, ne s'y confondrait pas.
const FAMILY: &str = "Famille d'épreuve";

/// La fenêtre attachée au bouchon, et ce que l'épreuve en observe.
struct Shown {
    harness: Harness<'static, Option<Window>>,
    rings: Receiver<()>,
    /// Chaque titre que la fenêtre a demandé, image après image.
    titles: Vec<String>,
    stub: Stub,
    /// Le gestionnaire de fichiers de la fenêtre, qui note et n'ouvre rien.
    folders: Arc<Folders>,
    /// Le lecteur de la fenêtre, qui fabrique ses images (SV-366).
    tapes: Arc<Tapes>,
    // Dernier : le runtime s'arrête après que la fenêtre, et son client,
    // sont lâchés.
    _runtime: Runtime,
}

impl Shown {
    fn new(mode: Mode, script: Script) -> Result<Self, Box<dyn StdError>> {
        Self::serving(mode, Answers::Each(script))
    }

    /// La fenêtre attachée à un bouchon qui répond sachant ce qu'il a déjà
    /// reçu : la relecture d'après une écriture n'est pas celle d'avant.
    fn seeing(script: Seeing) -> Result<Self, Box<dyn StdError>> {
        Self::serving(Mode::Serve, Answers::Seeing(script))
    }

    fn serving(mode: Mode, answers: Answers) -> Result<Self, Box<dyn StdError>> {
        Ok(Self::framed(Bench::serving(mode, answers)?, NARROW))
    }

    /// La fenêtre attachée à un bouchon qui répond par `script`, sur un
    /// écran large.
    fn wide(script: Script) -> Result<Self, Box<dyn StdError>> {
        let bench = Bench::serving(Mode::Serve, Answers::Each(script))?;
        Ok(Self::framed(bench, WIDE))
    }

    /// La fenêtre attachée à un bouchon qui répond sachant ce qu'il a déjà
    /// reçu, sur un écran large.
    fn wide_seeing(script: Seeing) -> Result<Self, Box<dyn StdError>> {
        let bench = Bench::serving(Mode::Serve, Answers::Seeing(script))?;
        Ok(Self::framed(bench, WIDE))
    }

    /// La fenêtre jointe au serveur partagé que le bouchon joue, sans projet
    /// donné.
    fn sharing(answers: Answers) -> Result<Self, Box<dyn StdError>> {
        Ok(Self::framed(Bench::sharing(answers)?, NARROW))
    }

    /// La fenêtre attachée par le client de `bench`, dans un harnais neuf
    /// de la taille `size`.
    fn framed(bench: Bench, size: Vec2) -> Self {
        let Bench {
            link,
            rings,
            stub,
            runtime,
        } = bench;
        let folders = Arc::new(Folders::default());
        let tapes = Arc::new(Tapes::default());
        let window = Window::new(
            Review::new(),
            link,
            Arc::clone(&folders) as _,
            Arc::clone(&tapes) as _,
        );
        // Le harnais joue ses premières images dès sa construction, et
        // leurs commandes ne se relisent plus. La fenêtre n'y entre
        // qu'après : chacune de ses images est alors une image que
        // l'épreuve lit, et aucun titre ne part hors de sa vue.
        let mut harness = Harness::builder()
            .with_size(size)
            .with_step_dt(FRAME)
            .build_ui_state(show, None);
        look::name(&harness.ctx, FAMILY);
        *harness.state_mut() = Some(window);
        Self {
            harness,
            rings,
            titles: Vec::new(),
            stub,
            folders,
            tapes,
            _runtime: runtime,
        }
    }

    /// Une image à chaque réponse, jusqu'à ce que `label` soit montré.
    fn until_shown(&mut self, label: &str) -> TestResult {
        loop {
            self.harness.step();
            self.titles.extend(titles(self.harness.output()));
            if self.shows(label) {
                return Ok(());
            }
            self.rings
                .recv_timeout(PATIENCE)
                .map_err(|_| format!("« {label} » jamais montré : {:?}", self.harness.root()))?;
        }
    }

    fn shows(&self, label: &str) -> bool {
        self.harness.query_by_label(label).is_some()
    }

    /// Une image à chaque réponse, jusqu'à ce que `done` soit vrai de la
    /// fenêtre.
    fn until(&mut self, done: impl Fn(&Self) -> bool) -> TestResult {
        loop {
            self.harness.step();
            if done(self) {
                return Ok(());
            }
            self.rings
                .recv_timeout(PATIENCE)
                .map_err(|_| format!("jamais vu : {:?}", self.harness.root()))?;
        }
    }

    /// Une image toutes les dix millisecondes, jusqu'à ce que `done` soit
    /// vrai de la fenêtre : ce qu'un fil hors du client rend, le choix
    /// d'un sélecteur, ne sonne pas, et [`Shown::until`] l'attendrait
    /// sans fin sous un poste chargé.
    #[cfg(unix)]
    fn polled(&mut self, done: impl Fn(&Self) -> bool) -> TestResult {
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + PATIENCE;
        loop {
            self.harness.step();
            if done(self) {
                return Ok(());
            }
            if Instant::now() > deadline {
                return Err(format!("jamais vu : {:?}", self.harness.root()).into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Une image à chaque réponse, jusqu'à ce qu'aucune écriture ne soit
    /// en vol.
    fn until_answered(&mut self) -> TestResult {
        loop {
            self.harness.step();
            if !self.writing() {
                return Ok(());
            }
            self.rings
                .recv_timeout(PATIENCE)
                .map_err(|_| "écriture jamais répondue")?;
        }
    }

    /// Vrai tant qu'une écriture de la fenêtre attend sa réponse.
    fn writing(&self) -> bool {
        let phase = self
            .harness
            .state()
            .as_ref()
            .map(|window| window.review.phase());
        matches!(phase, Some(Phase::Attached(desk)) if desk.writing())
    }
}

/// Une image de la fenêtre, une fois qu'elle est dans le harnais ; avec
/// la disposition que l'épreuve a posée ([`detached::split`]), le tableau
/// des fenêtres détachées autour, comme les onglets le tiennent.
fn show(ui: &mut egui::Ui, window: &mut Option<Window>) {
    let split = detached::layout(ui.ctx());
    if let Some(layout) = &split {
        crate::split::board::post(ui.ctx(), layout.clone(), crate::Screens::default());
    }
    if let Some(window) = window {
        window.ui(ui);
    }
    if let Some(mut layout) = split {
        for ask in crate::split::board::collect(ui.ctx()) {
            crate::split::board::apply(&mut layout, ask);
        }
        detached::keep(ui.ctx(), layout);
    }
}

/// Les titres qu'une image a demandés à la fenêtre native.
fn titles(output: &FullOutput) -> Vec<String> {
    let commands = output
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
