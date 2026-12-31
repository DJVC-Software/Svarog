//! L'onglet Diffusion (SV-409) : tout ce qui touche aux comptes reliés,
//! sous un seul onglet, en cinq vues qu'un sélecteur ouvre en tête de
//! page : Vue d'ensemble (les chiffres d'Analytique, SV-370), Analyse
//! (ce qui marche dans ce qu'on publie, SV-436 à SV-438), Publier et
//! File d'attente (ce que faisait Comptes, SV-372), Connexions (les clés
//! des connecteurs et le site Svarog, qui étaient dans Réglages). Les
//! connecteurs eux-mêmes se voient dans Réglages › Comptes (SV-495).
//!
//! **Les clés vivent ici plutôt que dans Réglages** : elles ne servent qu'à
//! Diffusion, et une vue sans clé mène à Connexions d'un clic au lieu de
//! dire d'aller chercher une autre page.
//!
//! L'état reste où il était : les chiffres dans [`Analytics`], les comptes,
//! la publication et les posts dans [`Accounts`]. Chaque vue ne réveille
//! que ce qu'elle montre : rien ne relève les chiffres tant que la Vue
//! d'ensemble n'est pas regardée.
//!
//! Ce que les vues ont vu se garde d'une ouverture à l'autre (SV-416,
//! `memo.rs`) : relu dès que les clés sont connues (à la construction, ou
//! quand le trousseau répond), réécrit dès qu'une lecture rentre.

mod header;
mod memo;

use std::path::PathBuf;

use egui::{RichText, ScrollArea, Ui};

use super::Tabs;
use super::accounts::Accounts;
use super::analytics::Analytics;
use crate::extension::Outlets;
use crate::insight::{Curves, Lessons};
use crate::publish::SiteConfig;
use crate::window::style;
use memo::Memo;
pub use memo::Stash;
pub(in crate::tabs) use memo::fresh;

/// Ce que le montage passe à Publier : un fichier exporté (SV-367), ou
/// une légende écrite dans l'onglet Générer (SV-473).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handoff {
    /// Le fichier à joindre.
    File(PathBuf),
    /// La légende, qui remplace celle qu'on tapait.
    Caption(String),
}

/// Une vue de Diffusion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Overview,
    Analysis,
    Publish,
    Queue,
    Connections,
}

impl View {
    /// Les vues, dans l'ordre du sélecteur.
    const ALL: [Self; 5] = [
        Self::Overview,
        Self::Analysis,
        Self::Publish,
        Self::Queue,
        Self::Connections,
    ];

    /// Le nom que le sélecteur montre.
    const fn name(self) -> &'static str {
        match self {
            Self::Overview => "Vue d'ensemble",
            Self::Analysis => "Analyse",
            Self::Publish => "Publier",
            Self::Queue => "File d'attente",
            Self::Connections => "Connexions",
        }
    }
}

/// L'onglet Diffusion : la vue regardée, et ce que chacune sait.
#[derive(Debug)]
pub(super) struct Broadcast {
    view: View,
    accounts: Accounts,
    analytics: Analytics,
    memo: Memo,
}

impl Broadcast {
    /// L'onglet, sur sa Vue d'ensemble, montrant ce que `stash` garde
    /// pour les clés du poste, dès qu'elles sont connues.
    pub(super) fn new(accounts: Accounts, analytics: Analytics, stash: Box<dyn Stash>) -> Self {
        let mut broadcast = Self {
            view: View::Overview,
            accounts,
            analytics,
            memo: Memo::new(stash),
        };
        if !broadcast.analytics.opening() {
            broadcast.load();
        }
        broadcast
    }

    /// Ce que le fichier garde pour les clés connues.
    fn load(&mut self) {
        let (keys, revision) = self.analytics.keys();
        let kept = self.memo.load(keys);
        if let Some(desk) = kept.desk {
            self.accounts.restore(desk, revision);
        }
        if let Some(survey) = kept.survey {
            self.analytics.restore(survey);
        }
        self.analytics.restore_archive(kept.archive);
    }

    /// Ce que le trousseau a rendu, à chaque image, quel que soit
    /// l'onglet : les clés arrivées, ce qui est gardé pour elles se montre.
    pub(super) fn settle(&mut self) {
        if self.analytics.settle_keys() {
            self.load();
        }
    }

    /// Les connecteurs d'extension rebranchés sur `outlets` (SV-507), dans
    /// Publier comme dans les chiffres et Réglages › Comptes.
    pub(super) fn replug(&mut self, outlets: &Outlets) {
        self.accounts.replug(outlets);
        self.analytics.replug(outlets);
    }

    /// La carte Comptes de Réglages (SV-495).
    pub(super) fn linked(&self, ui: &mut Ui) {
        self.analytics.linked(ui);
    }

    /// Ajoute à la publication le fichier ou la légende de `handoff`, et
    /// ouvre Publier où il se voit.
    pub(super) fn hand(&mut self, handoff: Handoff) {
        match handoff {
            Handoff::File(file) => self.accounts.add_file(file),
            Handoff::Caption(caption) => self.accounts.caption(caption),
        }
        self.view = View::Publish;
    }

    /// La page : l'en-tête et son sélecteur, puis la vue choisie.
    pub(super) fn show(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(8.0);
            if let Some(view) = header::show(ui, self.view) {
                self.view = view;
            }
            ui.add_space(16.0);
            let keys = self.analytics.keys();
            if self.view != View::Connections && self.analytics.opening() {
                opening(ui);
                return;
            }
            if self.view != View::Connections && keys.0.is_empty() {
                if missing(ui) {
                    self.view = View::Connections;
                }
                return;
            }
            match self.view {
                View::Overview => self.analytics.show(ui),
                View::Analysis => self.analytics.show_study(ui),
                View::Publish => self.accounts.show_publish(ui, keys),
                View::Queue => self.accounts.show_queue(ui, keys),
                View::Connections => self.connections(ui),
            }
        });
        self.analytics.link(self.accounts.take_links());
        let keys = self.analytics.keys().0;
        let seen = memo::Seen {
            survey: self.analytics.survey(),
            desk: self.accounts.desk(),
            archive: self.analytics.archive(),
        };
        self.memo.save(keys, &seen);
    }

    /// Les clés de chaque connecteur, puis le site Svarog, chacun dans sa
    /// carte.
    fn connections(&mut self, ui: &mut Ui) {
        self.analytics.settings(ui);
        ui.add_space(12.0);
        style::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            self.accounts.settings(ui);
        });
    }
}

/// La carte d'une vue sans clé ; vrai si on y demande Connexions.
fn missing(ui: &mut Ui) -> bool {
    style::card()
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            style::heading(ui, "Aucune clé Buffer");
            ui.label(
                RichText::new("Ajoute une clé d'API Buffer pour relier tes comptes.")
                    .color(style::MUTED),
            );
            ui.add_space(10.0);
            ui.add(style::primary("Ouvrir Connexions")).clicked()
        })
        .inner
}

/// La carte d'une vue tant que le trousseau n'a pas rendu les clés.
fn opening(ui: &mut Ui) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Lecture du trousseau…");
        ui.label(RichText::new("Tes clés arrivent du trousseau du système.").color(style::MUTED));
    });
}

/// Ici plutôt que dans `tabs.rs` : les clés, le site et les constats
/// sont l'affaire de Diffusion.
impl Tabs {
    /// Le réglage du site Svarog à écrire, s'il a changé depuis la
    /// dernière fois.
    pub fn take_site(&mut self) -> Option<&SiteConfig> {
        self.broadcast.accounts.take_site()
    }

    /// Les constats mesurés sur les posts que le conseil avant publication
    /// reprend (SV-439) ; aucun avant la première relève. L'analyse ne se
    /// refait que si les posts ou leurs étiquettes ont changé.
    pub fn lessons(&mut self) -> Lessons {
        self.broadcast.analytics.lessons()
    }

    /// Les courbes de rétention des posts publiés depuis Svarog, que la
    /// timeline de leur projet montre (SV-464) ; aucune avant un import.
    #[must_use]
    pub fn curves(&self) -> Curves {
        self.broadcast.analytics.curves()
    }

    /// Les noms des comptes de Diffusion, les chaînes que l'onglet Générer
    /// propose (SV-473) ; aucun avant la première lecture des comptes.
    #[must_use]
    pub fn channels(&self) -> Vec<String> {
        self.broadcast.accounts.names()
    }
}

#[cfg(all(test, unix))]
impl Tabs {
    /// Le sélecteur de « Importer un export… » remplacé par `program`,
    /// qu'une épreuve fait répondre à la place de zenity.
    pub(super) fn pick_exports_with(&mut self, program: PathBuf) {
        self.broadcast.analytics.pick_exports_with(program);
    }

    /// Le sélecteur de « Importer la courbe… » remplacé par `program`.
    pub(super) fn pick_curves_with(&mut self, program: PathBuf) {
        self.broadcast.analytics.pick_curves_with(program);
    }
}
