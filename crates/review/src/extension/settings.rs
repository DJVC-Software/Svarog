//! La section Extensions de Réglages (SV-407, ADR 0019) : chaque dossier
//! trouvé, sa commande exacte, et la case qui l'active ; depuis SV-511, de
//! quoi les installer, les mettre à jour, les retirer ; depuis SV-529,
//! l'onglet « Catalogue » des paquets à télécharger (`settings/shop.rs`).
//!
//! **La commande se montre telle qu'elle sera lancée**, un argument par
//! bloc, sans rien recoller : c'est ce que l'utilisateur approuve. Cocher
//! une extension ouvre d'abord ce qu'elle apporte et d'où elle vient
//! (`settings/review.rs`) ; l'activation ne part que de là.
//!
//! **L'activation prend effet à l'ouverture d'un projet** : c'est là que la
//! fenêtre choisit de servir son projet en HTTP et lance les extensions.
//! La page le dit, plutôt que de relancer un serveur sous un projet ouvert.
//!
//! **Recharger** (SV-498) relit le dossier, puis demande à la fenêtre de
//! relancer les extensions actives du projet ouvert : l'auteur qui change
//! son code le voit sans relancer la fenêtre ; un connecteur activé se
//! branche à Diffusion, un désactivé s'en va (SV-507). Un manifeste modifié reste
//! inactif jusqu'à ce qu'on le réactive, comme partout (ADR 0019).
//!
//! **Désinstaller passe par Recharger** (SV-511) : l'extension est
//! désactivée, la fenêtre reçoit les actives sans elle et arrête son
//! processus, et son dossier ne s'efface qu'à l'image suivante.

mod manage;
mod review;
mod row;
mod shop;

use std::path::PathBuf;
use std::sync::Arc;

use egui::{RichText, Ui};

use super::catalog::{Found, scan};
use super::install::{Git, Installer, Origin};
use super::packages::Packages;
use super::trust::Trust;
use crate::window::style;
use manage::Manager;
use review::Asking;
use shop::Shop;

/// Le bouton qui relit le dossier et relance les extensions.
pub(crate) const RELOAD: &str = "Recharger";

/// Les deux onglets de la section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Installed,
    Shop,
}

/// Les extensions du dossier, et la confiance qu'on leur donne.
#[derive(Debug)]
pub struct Catalog {
    root: PathBuf,
    found: Vec<Found>,
    /// La provenance de chaque extension de `found`, au même rang.
    origins: Vec<Option<Origin>>,
    trust: Trust,
    /// Vrai si la confiance a changé depuis qu'elle a été rendue à écrire.
    changed: bool,
    /// Vrai si Recharger a été cliqué depuis que la fenêtre l'a lu.
    reloaded: bool,
    /// Combien d'extensions étaient actives au dernier Recharger.
    relaunched: Option<usize>,
    /// Les installations et mises à jour, et ce qu'elles ont dit.
    manager: Manager,
    /// L'onglet montré.
    view: View,
    /// Le catalogue des paquets, lu à l'ouverture de son onglet.
    shop: Shop,
    /// La confirmation ouverte : activer ou désinstaller.
    asking: Option<Asking>,
    /// Les extensions désinstallées dont la fenêtre doit d'abord arrêter
    /// le processus ; vrai dans le second champ une fois les actives
    /// rendues sans elles.
    doomed: (Vec<String>, bool),
}

impl Catalog {
    /// Les extensions du dossier `root`, et la confiance `trust` que le
    /// fichier gardait ; on y installe par le git du poste.
    #[must_use]
    pub fn new(root: PathBuf, trust: Trust) -> Self {
        let installer = Installer::new(root.clone(), Arc::new(Git::system()));
        let mut catalog = Self {
            root,
            found: Vec::new(),
            origins: Vec::new(),
            trust,
            changed: false,
            reloaded: false,
            relaunched: None,
            manager: Manager::new(installer),
            view: View::Installed,
            shop: Shop::new(Packages::default()),
            asking: None,
            doomed: (Vec::new(), false),
        };
        catalog.rescan();
        catalog
    }

    /// La même section, qui lit le catalogue `packages` ; rien n'est lu
    /// avant qu'on ouvre son onglet.
    #[must_use]
    pub fn with_packages(mut self, packages: Packages) -> Self {
        let installer = self.manager.installer().clone();
        self.manager = Manager::new(installer.with_packages(packages.clone()));
        self.shop = Shop::new(packages);
        self
    }

    /// Les extensions valides et activées sous leur manifeste actuel.
    #[must_use]
    pub fn actives(&self) -> Vec<Found> {
        self.found
            .iter()
            .filter(|found| self.trust.active(found))
            .cloned()
            .collect()
    }

    /// La confiance à écrire, si elle a changé depuis la dernière fois.
    pub fn take_trust(&mut self) -> Option<&Trust> {
        std::mem::take(&mut self.changed).then_some(&self.trust)
    }

    /// Les extensions actives à relancer, si Recharger a été cliqué depuis
    /// la dernière fois ; une extension désinstallée n'en est plus, et son
    /// dossier peut tomber dès que la fenêtre a relancé sans elle.
    pub fn take_reload(&mut self) -> Option<Vec<Found>> {
        let reloaded = std::mem::take(&mut self.reloaded);
        self.doomed.1 |= reloaded && !self.doomed.0.is_empty();
        reloaded.then(|| self.actives())
    }

    /// La section, dans une carte de Réglages.
    pub fn settings(&mut self, ui: &mut Ui) {
        self.sweep();
        self.settle();
        style::heading(ui, "Extensions");
        ui.label(
            RichText::new(
                "Des programmes installés qui ajoutent des outils au montage. Une extension \
                 s'exécute avec tes droits : Svarog ne la confine pas. Active seulement \
                 celles dont tu connais l'auteur.",
            )
            .color(style::MUTED),
        );
        ui.label(
            RichText::new(format!("Dossier : {}", self.root.display()))
                .color(style::MUTED)
                .small(),
        );
        ui.add_space(8.0);
        self.tabs(ui);
        ui.add_space(8.0);
        if self.view == View::Shop {
            self.shop(ui);
            return;
        }
        self.manager.bar(ui);
        ui.add_space(8.0);
        self.rows(ui);
        ui.add_space(8.0);
        self.footer(ui);
    }
}

impl Catalog {
    /// Le dossier relu, et la provenance de chaque extension.
    fn rescan(&mut self) {
        self.found = scan(&self.root);
        self.origins = self
            .found
            .iter()
            .map(|found| Origin::read(&found.dir))
            .collect();
    }

    /// « Installées » et « Catalogue ».
    fn tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let count = self.found.len();
            for (view, name) in [
                (View::Installed, format!("Installées ({count})")),
                (View::Shop, "Catalogue".to_owned()),
            ] {
                if ui.selectable_label(self.view == view, name).clicked() {
                    self.view = view;
                }
            }
        });
    }

    /// Ce qui prend effet quand, et de quoi relire le dossier et relancer.
    fn footer(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new(
                "Une extension activée se lance à la prochaine ouverture d'un projet ; son \
                 connecteur se branche à Diffusion dès Recharger.",
            )
            .color(style::MUTED),
        );
        ui.horizontal(|ui| {
            let help = "Relit le dossier et relance les extensions actives du projet ouvert \
                        et les connecteurs, leur code relu, sans relancer la fenêtre ; \
                        branche les connecteurs activés et retire les désactivés.";
            if ui.button(RELOAD).on_hover_text(help).clicked() {
                self.reload();
            }
            if let Some(count) = self.relaunched {
                ui.label(RichText::new(relaunched(count)).color(style::MUTED));
            }
        });
    }

    /// Le dossier relu, et la demande de relancer les actives.
    fn reload(&mut self) {
        self.rescan();
        self.reloaded = true;
        self.relaunched = Some(self.actives().len());
    }
}

/// Ce que le dernier Recharger a trouvé d'actif : la fenêtre ne relance
/// que dans un projet servi pour ses extensions, la phrase n'en promet
/// donc pas plus.
fn relaunched(count: usize) -> String {
    match count {
        0 => "Dossier relu : aucune extension active.".to_owned(),
        1 => "Dossier relu : 1 extension active.".to_owned(),
        _ => format!("Dossier relu : {count} extensions actives."),
    }
}
