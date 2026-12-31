//! Le panneau d'export (SV-352), que `Exporter` ouvre et referme depuis la
//! barre : le préréglage, parmi ceux que le schéma de `render_start`
//! publie (`client/listing.rs`), le fichier, tapé, et `Lancer` ; puis l'état
//! du rendu, son avancement et `Annuler` ; fini, le fichier, la durée rendue
//! et `Ouvrir le dossier`.
//!
//! **Libellés et données seulement** : un champ porte son libellé, un
//! bouton son action, un état son constat court (`domain/export.rs`) ; un
//! refus se montre tel que le serveur l'écrit, son code puis son message.
//!
//! **Le fichier se juge au clic sur `Lancer`**, avant qu'aucun appel ne
//! parte (`domain/export/output.rs`), et ce qui l'empêche se dit au pied du
//! panneau. Un chemin déjà occupé se dit sous « échec » : c'est le client
//! qui regarde le disque, hors du fil de la fenêtre (`client/export.rs`).
//! Ni le préréglage ni le fichier ne se changent pendant un rendu.
//!
//! **Le dossier s'ouvre par un port** ([`Reveal`]) : le gestionnaire de
//! fichiers du système, que le binaire lance avec le dossier pour seul
//! argument, sans shell ; une épreuve le remplace, et aucune n'ouvre rien
//! sur le poste.
//!
//! **Flottant**, ancré sous la barre à droite, près du bouton qui l'ouvre :
//! sur un écran étroit comme sur un large, il ne prend la place d'aucun
//! panneau, et le montage continue dessous.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Align2, Button, Context, Grid, Label, ProgressBar, RichText, Ui, Window};

use super::Ask;
use super::bar::tell;
use super::style::{self, MUTED, TOLD};
use crate::domain::{Export, Order, Output, Rendering};
use choices::{bands, choices};
use cover::Covering;
use master::Mastering;
use sound::Sounding;

/// Le titre du panneau.
const TITLE: &str = "Export";
/// Le bouton qui lance l'export.
const LAUNCH: &str = "Lancer";
/// Le bouton qui l'arrête.
const HALT: &str = "Annuler";
/// Le bouton qui montre le dossier du fichier écrit.
const REVEAL: &str = "Ouvrir le dossier";
/// Le fichier exporté, passé à l'onglet Diffusion (SV-367, SV-409).
const PUBLISH: &str = "Publier";
/// Ce que le panneau dit quand le gestionnaire de fichiers ne se lance pas.
const UNREVEALED: &str = "dossier non ouvert";
/// La case qui accepte un projet d'un autre cadre, mis en bandes.
const LETTERBOX: &str = "Bandes si le cadre diffère";
/// Ce que la case dit au survol.
const LETTERBOX_HINT: &str = "Sans elle, un projet d'un autre format que le préréglage est \
    refusé : recadre-le, ou coche pour l'exporter entier avec des bandes noires.";
/// La largeur du panneau, en points.
const WIDTH: f32 = 380.0;

mod choices;
mod cover;
mod done;
mod master;
mod path;
mod sound;

/// Ce qui montre un dossier au propriétaire : le gestionnaire de fichiers
/// du système.
///
/// Le trait appartient à la fenêtre, qui l'appelle ; le binaire
/// l'implémente, et les épreuves le remplacent par un port qui note.
pub trait Reveal: fmt::Debug {
    /// Montre `folder`, sans attendre que le gestionnaire se ferme.
    ///
    /// # Errors
    ///
    /// Ce qui a empêché de le lancer.
    fn reveal(&self, folder: &Path) -> io::Result<()>;
}

/// Le panneau : ouvert ou non, ce qui y est choisi et tapé, ce que le
/// dernier clic laisse à dire, et le port du gestionnaire de fichiers.
#[derive(Debug)]
pub(super) struct Exporter {
    open: bool,
    /// Le préréglage choisi, que les conseils avant publication visent.
    pub(super) preset: Option<String>,
    file: String,
    letterbox: bool,
    said: Option<String>,
    reveal: Arc<dyn Reveal>,
    /// Le fichier qu'on vient de demander à publier (SV-367), que l'onglet
    /// Diffusion prendra.
    published: Option<PathBuf>,
    /// La carte Master (SV-475), que la relecture tient à jour.
    pub(super) master: Mastering,
    /// La carte Son (SV-484), que la relecture tient à jour.
    pub(super) sound: Sounding,
    /// La carte Couverture (SV-488), que la relecture tient à jour.
    pub(super) cover: Covering,
}

impl Exporter {
    /// Le panneau fermé, son fichier vide, qui montre un dossier par
    /// `reveal`.
    pub(super) fn new(reveal: Arc<dyn Reveal>) -> Self {
        Self {
            open: false,
            preset: None,
            file: String::new(),
            letterbox: false,
            said: None,
            reveal,
            published: None,
            master: Mastering::default(),
            sound: Sounding::default(),
            cover: Covering::default(),
        }
    }

    /// Ouvre le panneau fermé, ferme l'ouvert.
    pub(super) const fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// Le panneau, s'il est ouvert, sur `export` et les `presets` publiés ;
    /// et ce qu'un de ses boutons demande au modèle.
    pub(super) fn show(
        &mut self,
        ctx: &Context,
        presets: &[String],
        export: &Export,
    ) -> Option<Ask> {
        if !self.open {
            return None;
        }
        // Une largeur bornée : un chemin long passe à la ligne au lieu
        // d'étirer le panneau sur tout l'écran, et se lit en entier.
        let shown = Window::new(TITLE)
            .anchor(Align2::RIGHT_TOP, [-12.0, 52.0])
            .collapsible(false)
            .resizable(false)
            .default_width(WIDTH)
            .max_width(WIDTH)
            .show(ctx, |ui| self.contents(ui, presets, export));
        shown.and_then(|shown| shown.inner).flatten()
    }

    /// La commande, l'état du rendu, puis ce que le dernier clic laisse à
    /// dire.
    fn contents(&mut self, ui: &mut Ui, presets: &[String], export: &Export) -> Option<Ask> {
        let free = !export.rendering().ongoing();
        let launched = self.order(ui, presets, export);
        self.sound.show(ui, free);
        self.cover.show(ui, self.preset.as_deref(), free);
        let mastered = self.master.show(ui, self.preset.as_deref(), free);
        let halted = self.state(ui, export);
        if let Some(said) = &self.said {
            ui.label(RichText::new(said).color(TOLD));
        }
        launched.or(mastered).or(halted)
    }

    /// Le préréglage, le fichier, et `Lancer`, qui juge le fichier tapé.
    /// `Lancer` est le bouton principal du panneau, sauf une fois le rendu
    /// fini : c'est alors `Publier`, un seul bouton plein par zone.
    fn order(&mut self, ui: &mut Ui, presets: &[String], export: &Export) -> Option<Ask> {
        let free = !export.rendering().ongoing();
        if self
            .preset
            .as_ref()
            .is_none_or(|chosen| !presets.contains(chosen))
        {
            self.preset = presets.first().cloned();
        }
        Grid::new("export")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Préréglage").color(MUTED));
                ui.add_enabled_ui(free, |ui| choices(ui, &mut self.preset, presets));
                ui.end_row();
                let label = ui.label(RichText::new("Fichier").color(MUTED));
                path::field(ui, &mut self.file, free, label.id);
                ui.end_row();
                bands(ui, &mut self.letterbox, free);
            });
        let enabled = free && self.preset.is_some();
        let launch = if matches!(export.rendering(), Rendering::Done(_)) {
            Button::new(LAUNCH)
        } else {
            style::primary(LAUNCH)
        };
        if !ui.add_enabled(enabled, launch).clicked() {
            return None;
        }
        self.launch()
    }

    /// L'ordre de rendu du préréglage choisi vers le fichier tapé, ou ce
    /// qui empêche ce fichier, dit au pied du panneau.
    fn launch(&mut self) -> Option<Ask> {
        let preset = self.preset.clone()?;
        let ordered = Output::typed(&self.file)
            .map_err(|refused| refused.to_string())
            .and_then(|output| Ok((output, self.cover.order()?)));
        match ordered {
            Ok((output, cover)) => {
                self.said = None;
                Some(Ask::Launch(Order {
                    preset,
                    output,
                    letterbox: self.letterbox,
                    sound: self.sound.sound(),
                    cover,
                }))
            }
            Err(refused) => {
                self.said = Some(refused);
                None
            }
        }
    }

    /// L'état du rendu, son avancement et `Annuler` tant qu'il tourne ; fini,
    /// le fichier, la durée et `Ouvrir le dossier` ; échoué, son refus.
    fn state(&mut self, ui: &mut Ui, export: &Export) -> Option<Ask> {
        let rendering = export.rendering();
        let label = rendering.label()?;
        // Un échec et un arrêt sont des constats, dans la teinte de ceux de
        // la barre ; le reste, un état parmi d'autres.
        let told = matches!(rendering, Rendering::Failed(_) | Rendering::Cancelled);
        ui.separator();
        for warning in export.warnings() {
            ui.add(Label::new(RichText::new(warning).color(TOLD)).wrap());
        }
        let halted = ui
            .horizontal(|ui| {
                ui.label(RichText::new(label).color(if told { TOLD } else { MUTED }));
                let halting = matches!(
                    rendering,
                    Rendering::Starting | Rendering::Queued | Rendering::Running(_)
                );
                (halting && ui.button(HALT).clicked()).then_some(Ask::Halt)
            })
            .inner;
        // Sur sa ligne : la barre prend toute la largeur qu'on lui laisse,
        // et repousserait un bouton posé après elle hors du panneau.
        if let Rendering::Running(Some(percent)) = rendering {
            let done = f32::from(*percent) / 100.0;
            ui.add(ProgressBar::new(done).text(format!("{percent} %")));
        }
        match (rendering, export.output()) {
            (Rendering::Done(duration), Some(output)) => {
                self.done(ui, output, (*duration, export.stems(), export.cover()));
            }
            (Rendering::Failed(said), _) => {
                ui.horizontal_wrapped(|ui| tell(ui, said));
            }
            _ => {}
        }
        halted
    }

    /// Le fichier exporté qu'on vient de demander à publier.
    pub(super) const fn take_published(&mut self) -> Option<PathBuf> {
        self.published.take()
    }
}

impl super::Window {
    /// Le fichier exporté qu'on vient de demander à publier (SV-367), ou
    /// la légende écrite dans l'onglet Générer (SV-473) : le poste le
    /// passe à l'onglet Diffusion.
    pub fn take_published(&mut self) -> Option<crate::Handoff> {
        let file = self.exporter.take_published().map(crate::Handoff::File);
        let caption = || {
            self.forge
                .as_mut()?
                .caption
                .take()
                .map(crate::Handoff::Caption)
        };
        file.or_else(caption)
    }
}
