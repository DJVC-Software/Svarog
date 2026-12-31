//! Les onglets du poste (SV-369) : la barre étroite à gauche de la fenêtre,
//! et la page de l'onglet choisi. Montage loge l'écran de montage tel qu'il
//! était, accueil compris ; les autres ont chacun leur page. Diffusion
//! (SV-409) réunit ce qui était Comptes et Analytique.
//!
//! **L'ordre et ce qui est caché se gardent** dans un fichier que le binaire
//! lit et écrit, à la frontière (`cmd/svarog-review`) : ici, seulement le
//! jugement de ce qu'il porte, et le constat qu'il a changé. Montage et
//! Réglages ne se cachent pas : sans Montage le poste ne monterait plus, et
//! sans Réglages rien ne rendrait un onglet caché.
//!
//! **Chaque onglet peut avoir sa fenêtre** (SV-456, `windows.rs`) : sa page
//! s'y dessine par le même code, sur le même état ; la principale montre
//! alors le premier onglet resté chez elle.

mod accounts;
pub(crate) mod analytics;
mod broadcast;
mod config;
mod converter;
mod network;
mod rail;
mod settings;
#[cfg(test)]
mod tests;
mod unhook;
mod windows;

use std::path::PathBuf;

use egui::{CentralPanel, Id, Key, Modifiers, Ui};

use crate::extension::{Catalog, Trust};
use crate::insight::Places;
use crate::provider::{Book, Providers, SharedProviders};
use crate::split::{Screens, board};

pub use accounts::Accounts;
pub use analytics::Analytics;
pub use config::{Tab, TabsConfig};
pub use converter::Converter;

use broadcast::Broadcast;
pub use broadcast::Handoff;
pub use broadcast::Stash;

/// Ce que savent les onglets qui ont une page à eux : Diffusion (les
/// comptes Buffer et leurs chiffres, qui partagent les clés) et
/// Convertisseur.
#[derive(Debug)]
pub struct Pages {
    /// Les comptes Buffer, la publication et les posts.
    pub accounts: Accounts,
    /// Les chiffres, et les clés Buffer.
    pub analytics: Analytics,
    /// Les liens convertis en médias.
    pub converter: Converter,
    /// Les extensions, que Réglages liste et active (SV-407).
    pub extensions: Catalog,
    /// Le fichier où Diffusion garde ce qu'elle a vu (SV-416).
    pub stash: Box<dyn Stash>,
    /// Où vivent les fichiers de l'analyse (SV-438).
    pub places: Places,
}

/// Les onglets : celui qu'on regarde, leur réglage, et ce que chacun sait.
#[derive(Debug)]
pub struct Tabs {
    current: Tab,
    config: TabsConfig,
    broadcast: Broadcast,
    converter: Converter,
    extensions: Catalog,
    /// Les fournisseurs de génération (SV-471), une fois que le binaire
    /// les a branchés au trousseau et au runtime ; partagés avec l'onglet
    /// Générer du montage (SV-472), sur le même fil.
    providers: Option<SharedProviders>,
    /// Vrai si le réglage a changé depuis qu'il a été rendu à écrire.
    changed: bool,
    /// Les écrans branchés, où les fenêtres détachées se rouvrent.
    screens: Screens,
    /// L'heure d'egui où une fenêtre détachée a bougé pour la dernière
    /// fois, tant que sa place n'est pas écrite.
    moved: Option<f64>,
}

impl Tabs {
    /// Les onglets que `config` range, sur Montage ; `pages` sont ceux qui
    /// ont une page à eux.
    #[must_use]
    pub fn new(config: TabsConfig, pages: Pages) -> Self {
        let Pages {
            accounts,
            analytics,
            converter,
            extensions,
            stash,
            places,
        } = pages;
        let mut analytics = analytics;
        analytics.place(places);
        Self {
            current: Tab::Editing,
            config,
            broadcast: Broadcast::new(accounts, analytics, stash),
            converter,
            extensions,
            providers: None,
            changed: false,
            screens: Screens::default(),
            moved: None,
        }
    }

    /// L'onglet regardé.
    #[must_use]
    pub const fn current(&self) -> Tab {
        self.current
    }

    /// Une image : la barre, puis la page de l'onglet regardé, puis la
    /// fenêtre de chaque onglet détaché ; celle de Montage est ce que
    /// `editing` dessine, qui rend le fichier exporté qu'on y demande à
    /// publier (SV-367).
    pub fn show(&mut self, ui: &mut Ui, editing: impl FnOnce(&mut Ui) -> Option<Handoff>) {
        self.broadcast.settle();
        self.keys(ui);
        if let Some(asked) = rail::show(ui, &self.config, self.current) {
            self.rail(ui.ctx(), asked);
        }
        // La timeline lit l'aimant de la musique dans le contexte (SV-452),
        // sous le type seul, comme la police (`look.rs`).
        let snap = self.config.snap();
        ui.ctx().data_mut(|data| data.insert_temp(Id::NULL, snap));
        board::post(ui.ctx(), self.config.layout().clone(), self.screens.clone());
        let mut editing = Some(editing);
        match self.at_home() {
            Some(tab) => self.page(ui, tab, &mut editing),
            None => self.empty(ui),
        }
        self.windows(ui, &mut editing);
        self.settle(ui.ctx());
        // Un premier envoi se confirme où qu'on soit : l'envoi d'un autre
        // onglet (SV-472, SV-473) passe par la même fenêtre.
        if let Some(mut providers) = self.lent() {
            providers.consent(ui.ctx());
        }
    }

    /// Les fournisseurs de génération, que Réglages montre (SV-471), et
    /// que l'onglet Générer du montage emprunte ([`Tabs::providers`]).
    pub fn equip(&mut self, providers: Providers) {
        self.providers = Some(std::rc::Rc::new(std::cell::RefCell::new(providers)));
    }

    /// Les fournisseurs, à prêter à l'onglet Générer (SV-472).
    #[must_use]
    pub fn providers(&self) -> Option<SharedProviders> {
        self.providers.clone()
    }

    /// Le livre des fournisseurs, à écrire s'il a changé depuis la
    /// dernière fois.
    pub fn take_book(&mut self) -> Option<Book> {
        self.lent()
            .and_then(|mut providers| providers.take_book().cloned())
    }

    /// Les fournisseurs, s'il y en a et que personne ne les tient : tous
    /// les emprunts se suivent sur le fil de la fenêtre, aucun ne dure
    /// d'une image à l'autre.
    fn lent(&self) -> Option<std::cell::RefMut<'_, Providers>> {
        self.providers.as_ref()?.try_borrow_mut().ok()
    }

    /// La page de `tab`, dans `ui` ; celle de Montage, `editing` s'il n'a
    /// pas encore dessiné dans cette image.
    fn page(
        &mut self,
        ui: &mut Ui,
        tab: Tab,
        editing: &mut Option<impl FnOnce(&mut Ui) -> Option<Handoff>>,
    ) {
        match tab {
            Tab::Editing => {
                // Un export à publier, ou une légende écrite dans Générer
                // (SV-473), se voit là où il part : dans Diffusion › Publier.
                if let Some(handoff) = editing.take().and_then(|draw| draw(ui)) {
                    self.broadcast.hand(handoff);
                    self.reveal(ui.ctx(), Tab::Broadcast);
                }
            }
            Tab::Broadcast => {
                CentralPanel::default().show(ui, |ui| self.broadcast.show(ui));
            }
            Tab::Converter => {
                let imported = CentralPanel::default()
                    .show(ui, |ui| self.converter.show(ui))
                    .inner;
                // Un fichier importé se voit là où il arrive : au montage.
                if imported {
                    self.reveal(ui.ctx(), Tab::Editing);
                }
            }
            Tab::Settings => {
                let changed = CentralPanel::default()
                    .show(ui, |ui| {
                        let mut lent = self
                            .providers
                            .as_ref()
                            .and_then(|p| p.try_borrow_mut().ok());
                        let elsewhere = settings::Elsewhere {
                            extensions: &mut self.extensions,
                            providers: lent.as_deref_mut(),
                            broadcast: &self.broadcast,
                        };
                        settings::show(ui, &mut self.config, elsewhere)
                    })
                    .inner;
                self.changed |= changed;
            }
        }
    }

    /// Le réglage à écrire, s'il a changé depuis la dernière fois.
    pub fn take_changed(&mut self) -> Option<&TabsConfig> {
        std::mem::take(&mut self.changed).then_some(&self.config)
    }

    /// La confiance donnée aux extensions, à écrire si elle a changé
    /// depuis la dernière fois.
    pub fn take_trust(&mut self) -> Option<&Trust> {
        self.extensions.take_trust()
    }

    /// Les fichiers convertis à importer dans le projet ouvert, depuis la
    /// dernière fois.
    pub fn take_imports(&mut self) -> Vec<PathBuf> {
        self.converter.take_imports()
    }

    /// Ctrl+1 à Ctrl+4 : l'onglet à ce rang de la barre, dans la fenêtre
    /// qui a le focus ; sa page, ou sa fenêtre s'il en a une.
    fn keys(&mut self, ui: &Ui) {
        const KEYS: [Key; 4] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4];
        let shown = self.config.shown();
        for (key, tab) in KEYS.iter().zip(shown) {
            if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, *key)) {
                self.reveal(ui.ctx(), tab);
            }
        }
    }
}
