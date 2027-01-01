//! L'installation et la mise à jour vues de Réglages (SV-511) : le champ
//! de la source, `Parcourir…` et `Archive…`, le bouton Installer, et ce
//! que le dernier geste a dit.
//!
//! **Le travail tourne dans un fil** : un clone ou une grosse archive
//! prennent des secondes, et la fenêtre continue de se dessiner ; le
//! résultat arrive à une image suivante, qui réveille la fenêtre.
//!
//! **Un nom déjà pris se confirme** : le refus `Exists` ouvre la question
//! « La remplacer ? », et seul Remplacer relance l'installation qui écrase.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use egui::{Context, RichText, TextEdit, Ui};

use crate::extension::install::{InstallError, Installed, Installer, Source};
use crate::picker::{Pick, Picker};
use crate::window::style;

/// Ce que le fil fait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Job {
    Install,
    Update,
}

/// Ce que le dernier geste laisse à dire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Told {
    Done(String),
    Failed(String),
}

/// Ce qu'un fil rend.
pub(super) type Outcome = Result<Installed, InstallError>;

/// Ce qu'on demande d'installer : une source lue, ou un mot tapé que le
/// fil cherchera au catalogue, pour que la fenêtre n'attende pas le réseau.
#[derive(Clone, Debug)]
enum Wanted {
    Ready(Source),
    Named(String),
}

/// Le travail en cours, et ce qu'il installe, pour le reprendre si le nom
/// est pris.
#[derive(Debug)]
struct Running {
    job: Job,
    source: Option<Wanted>,
    done: Receiver<Outcome>,
}

/// Une installation refusée faute de place sous son nom.
#[derive(Clone, Debug)]
struct Taken {
    source: Wanted,
    name: String,
    version: String,
}

#[derive(Debug)]
pub(super) struct Manager {
    installer: Installer,
    picker: Picker<()>,
    typed: String,
    running: Option<Running>,
    taken: Option<Taken>,
    pub(super) told: Option<Told>,
}

impl Manager {
    pub(super) fn new(installer: Installer) -> Self {
        Self {
            installer,
            picker: Picker::system(),
            typed: String::new(),
            running: None,
            taken: None,
            told: None,
        }
    }

    pub(super) const fn busy(&self) -> bool {
        self.running.is_some()
    }

    pub(super) const fn installer(&self) -> &Installer {
        &self.installer
    }

    /// Installe `source` dans un fil ; `replace` écrase un nom pris.
    pub(super) fn install(&mut self, source: Source, replace: bool, ctx: &Context) {
        self.want(Wanted::Ready(source), replace, ctx);
    }

    /// Installe `wanted` dans un fil, le mot tapé cherché d'abord au
    /// catalogue.
    fn want(&mut self, wanted: Wanted, replace: bool, ctx: &Context) {
        let installer = self.installer.clone();
        let kept = wanted.clone();
        self.spawn((Job::Install, Some(kept)), ctx, move || {
            let source = match wanted {
                Wanted::Ready(source) => source,
                Wanted::Named(text) => installer.resolve(&text)?,
            };
            installer.install(&source, replace)
        });
    }

    /// Met à jour l'extension `name` dans un fil.
    pub(super) fn update(&mut self, name: String, ctx: &Context) {
        let installer = self.installer.clone();
        self.spawn((Job::Update, None), ctx, move || installer.update(&name));
    }

    fn spawn(
        &mut self,
        (job, source): (Job, Option<Wanted>),
        ctx: &Context,
        work: impl FnOnce() -> Outcome + Send + 'static,
    ) {
        if self.busy() {
            return;
        }
        let (sender, done) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            // Une fenêtre fermée entre-temps n'attend plus de réponse.
            let _ = sender.send(work());
            ctx.request_repaint();
        });
        (self.told, self.taken) = (None, None);
        self.running = Some(Running { job, source, done });
    }

    /// Ce que le fil vient de rendre, et ce qu'il faisait ; le chemin que
    /// le sélecteur vient de choisir entre dans le champ.
    pub(super) fn take_done(&mut self) -> Option<(Job, Outcome)> {
        if let Some(((), path)) = self.picker.take() {
            self.typed = path.display().to_string();
        }
        let running = self.running.as_ref()?;
        let outcome = match running.done.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Ok(outcome) => outcome,
            Err(TryRecvError::Disconnected) => Err(InstallError::Git("travail interrompu".into())),
        };
        let running = self.running.take()?;
        if let (Err(InstallError::Exists { name, version }), Some(source)) =
            (&outcome, running.source)
        {
            self.taken = Some(Taken {
                source,
                name: name.clone(),
                version: version.clone(),
            });
        }
        Some((running.job, outcome))
    }
}

impl Manager {
    /// Le champ de la source, ses deux sélecteurs et Installer, puis ce
    /// qui est en cours, à confirmer ou dit.
    pub(super) fn bar(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Installer une extension").strong());
        ui.horizontal(|ui| {
            let hint =
                "Dossier, archive .zip ou .tar.gz, adresse https:// ou git@, ou nom d'un paquet";
            ui.add(
                TextEdit::singleline(&mut self.typed)
                    .hint_text(hint)
                    .desired_width(300.0),
            );
            let free = !self.picker.open();
            let folder = ui.add_enabled(free, egui::Button::new("Parcourir…"));
            if folder
                .on_hover_text("Choisir le dossier d'une extension")
                .clicked()
            {
                self.picker.ask((), Pick::Extension, ui.ctx());
            }
            let archive = ui.add_enabled(free, egui::Button::new("Archive…"));
            if archive
                .on_hover_text("Choisir une archive .zip ou .tar.gz")
                .clicked()
            {
                self.picker.ask((), Pick::ExtensionArchive, ui.ctx());
            }
            let ready = !self.busy() && !self.typed.trim().is_empty();
            if ui.add_enabled(ready, style::primary("Installer")).clicked() {
                match Source::parse(&self.typed) {
                    Ok(source) => self.install(source, false, ui.ctx()),
                    Err(InstallError::Source(_)) => {
                        self.want(Wanted::Named(self.typed.clone()), false, ui.ctx());
                    }
                    Err(error) => self.told = Some(Told::Failed(error.to_string())),
                }
            }
        });
        self.state(ui);
    }

    /// Le travail en cours, la question d'un nom pris, ou ce qui est dit.
    pub(super) fn state(&mut self, ui: &mut Ui) {
        if let Some(running) = &self.running {
            let doing = match running.job {
                Job::Install => "Installation en cours…",
                Job::Update => "Mise à jour en cours…",
            };
            ui.label(RichText::new(doing).color(style::MUTED));
        }
        if let Some(taken) = self.taken.clone() {
            let asked = format!(
                "« {} » est déjà installée ({}). La remplacer ? Elle sera désactivée.",
                taken.name, taken.version
            );
            ui.label(RichText::new(asked).color(style::TOLD));
            ui.horizontal(|ui| {
                if ui.button("Remplacer").clicked() {
                    self.want(taken.source, true, ui.ctx());
                }
                if ui.button("Annuler").clicked() {
                    self.taken = None;
                }
            });
        } else if let Some(told) = &self.told {
            let (text, color) = match told {
                Told::Done(text) => (text, style::MUTED),
                Told::Failed(text) => (text, style::TOLD),
            };
            ui.label(RichText::new(text).color(color));
        }
    }
}

impl super::Catalog {
    /// Ce que le dernier travail a rendu : le dossier relu ; une extension
    /// installée arrive désactivée, même sous un nom qui avait été activé.
    pub(super) fn settle(&mut self) {
        let Some((job, outcome)) = self.manager.take_done() else {
            return;
        };
        self.rescan();
        let told = match outcome {
            Ok(installed) => {
                let name = &installed.manifest.name;
                if job == Job::Install
                    && let Some(found) = self.found.iter().find(|found| found.folder == *name)
                {
                    self.changed |= self.trust.active(found) || self.trust.outdated(found);
                    self.trust.set(found, false);
                }
                Told::Done(done(job, &installed))
            }
            Err(InstallError::Exists { .. }) => return,
            Err(error) => Told::Failed(error.to_string()),
        };
        self.manager.told = Some(told);
    }
}

/// Ce qu'un travail réussi dit.
fn done(job: Job, installed: &Installed) -> String {
    let manifest = &installed.manifest;
    match job {
        Job::Install => format!(
            "« {} » {} installée, désactivée : relis ce qu'elle apporte avant de la cocher.",
            manifest.title, manifest.version
        ),
        Job::Update => format!(
            "« {} » est en {} ; Recharger la relance.",
            manifest.title, manifest.version
        ),
    }
}
