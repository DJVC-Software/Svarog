//! L'onglet Générer (SV-472) hors de l'écran : le fil de chat d'un projet,
//! la demande qu'on y tape, les envois partis chez les fournisseurs de
//! SV-471, et les fichiers qu'ils rendent.
//!
//! - `thread.rs` est le fil tel qu'il se garde, sans clé ;
//! - `store.rs` ce qui s'écrit sur le disque : le résultat à côté du fil,
//!   le fil, et la copie rangée dans la bibliothèque ;
//! - `turns.rs` les gestes d'une carte : Encore, Plus court, Variante,
//!   Ajouter à la bibliothèque.
//!
//! **Le fil vit avec le projet**, dans `generer/` à côté du `.svarog` :
//! son dossier est sous une racine du serveur dès que le projet l'est, et
//! un résultat s'y importe ou s'y pose sur la timeline comme un fichier
//! de la bibliothèque.
//!
//! **Rien ne part sans un geste** : un envoi naît d'un clic (Envoyer,
//! Encore, Plus court), passe par la confirmation du premier envoi de
//! SV-471, et n'est jamais refait seul — ni à l'échec, ni à la relecture.

mod brief;
mod pen;
mod presets;
mod send;
mod store;
mod style;
#[cfg(test)]
mod tests;
mod thread;
mod turns;
mod writer;

use std::path::PathBuf;

use crate::domain::ProjectPath;
use crate::provider::{Capability, SharedProviders, Ticket};

pub(crate) use brief::BUDGET;
pub(crate) use store::{shelf, slug};
pub(crate) use thread::{Outcome, Request, Thread, Turn, Writing};
pub(crate) use writer::Writer;

/// Le dossier des générations, à côté du projet.
pub(crate) const FOLDER: &str = "generer";

/// La demande qu'on tape, au-dessus du champ.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draft {
    pub kind: Capability,
    /// Le compte choisi ; le premier qui sait faire la sorte, sinon.
    pub account: Option<String>,
    pub prompt: String,
    /// La durée, en secondes à l'écran ; aucune pour celle du fournisseur.
    pub seconds: Option<f32>,
    pub voice: String,
    pub reference: Option<PathBuf>,
    /// La chaîne, l'accroche et la sorte d'une demande de texte (SV-473).
    pub writing: Writing,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            kind: Capability::Effect,
            account: None,
            prompt: String::new(),
            seconds: None,
            voice: String::new(),
            reference: None,
            writing: Writing::default(),
        }
    }
}

/// L'onglet Générer d'un projet.
#[derive(Debug)]
pub(crate) struct Forge {
    providers: SharedProviders,
    dir: PathBuf,
    pub(crate) thread: Thread,
    tickets: Vec<(u32, Ticket)>,
    pub(crate) draft: Draft,
    /// Vrai si le panneau de gauche montre l'onglet.
    pub(crate) open: bool,
    /// Ce que le dernier geste laisse à dire.
    pub(crate) told: Option<String>,
    /// Les chaînes, leurs exemples et le catalogue d'accroches (SV-473).
    pub(crate) writer: Writer,
    /// Un texte du fil à faire légende de Diffusion › Publier.
    pub(crate) caption: Option<String>,
}

impl Forge {
    /// L'onglet du projet `project`, ses envois par `providers` ; le fil
    /// gardé à côté du projet, s'il y en a un.
    pub(crate) fn new(providers: SharedProviders, project: &ProjectPath) -> Self {
        let dir = project.folder().join(FOLDER);
        let thread = Thread::read(&std::fs::read(dir.join(store::THREAD)).unwrap_or_default());
        Self {
            providers,
            dir,
            thread,
            tickets: Vec::new(),
            draft: Draft::default(),
            open: false,
            told: None,
            writer: Writer::default(),
            caption: None,
        }
    }

    /// Les fournisseurs, empruntés le temps d'un geste.
    pub(crate) fn providers(&self) -> &SharedProviders {
        &self.providers
    }

    /// Le fichier rendu par le tour `id`, s'il en a un.
    pub(crate) fn file(&self, id: u32) -> Option<PathBuf> {
        match &self.thread.turn(id)?.outcome {
            Outcome::Made { file } => Some(self.dir.join(file)),
            _ => None,
        }
    }

    /// La demande tapée envoyée ; ce qui l'empêche de partir, sinon.
    pub(crate) fn send(&mut self) -> Result<(), String> {
        let request = self.request()?;
        self.dispatch(request);
        self.draft.prompt.clear();
        Ok(())
    }

    fn failed(&mut self, id: u32, why: String) {
        self.settled(id, Outcome::Failed(why));
    }

    fn settled(&mut self, id: u32, outcome: Outcome) {
        if let Some(turn) = self.thread.turn_mut(id) {
            turn.outcome = outcome;
        }
        self.kept();
    }

    /// Le fil gardé à côté du projet ; ce qui l'empêche, dit sous le champ.
    fn kept(&mut self) {
        if let Err(error) = store::keep(&self.dir, &self.thread) {
            self.told = Some(format!("fil non gardé : {error}"));
        }
    }
}

/// `millis`, en secondes à l'écran.
#[expect(
    clippy::cast_precision_loss,
    reason = "une durée de fournisseur, sous dix minutes, tient dans la mantisse"
)]
pub(crate) fn seconds(millis: u32) -> f32 {
    millis as f32 / 1000.0
}

/// `seconds` à l'écran, en millisecondes.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "une durée d'écran bornée par le curseur, positive et sous dix minutes"
)]
fn to_millis(seconds: f32) -> u32 {
    (seconds.max(0.0) * 1000.0).round() as u32
}
