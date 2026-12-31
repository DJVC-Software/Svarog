//! La carte Couverture du panneau d'export (SV-488) : la case qui écrit,
//! à côté du fichier, l'image d'un instant en PNG, le titre que tu tapes
//! posé dessus sous le modèle choisi, hors de l'interface du réseau du
//! préréglage ; et son aperçu (`sketch.rs`).
//!
//! **L'instant suit la tête de lecture** tant que son champ est vide ;
//! `Tête de lecture` l'y écrit, pour le garder. Il se tape en secondes,
//! comme un fondu (`0,5`, `12`, `1/3`), et ce qui ne se lit pas se dit
//! sous la carte, sans appel.
//!
//! **Le projet n'est pas touché** : le titre ne vit que dans
//! `render_start` (`cover`), et le serveur le pose sur sa seule image.

use std::sync::Arc;

use egui::{Checkbox, ComboBox, Grid, RichText, TextEdit, TextureHandle, Ui};
use svarog_render::FontIndex;
use svarog_timeline::{Network, TextPreset, Timecode};

use super::super::inspector::text::thumb;
use super::super::style::{DETAIL, MUTED, TOLD};
use crate::domain::{CoverOrder, Resolution, read_seconds, shown_seconds};
use sketch::Sketch;

mod sketch;

/// La case de la carte.
const TITLE: &str = "Couverture";
/// Ce qu'elle dit au survol.
const HINT: &str = "Écris aussi une image PNG à côté du fichier : l'image de l'instant \
    choisi, ton titre posé hors de l'interface du réseau.";
/// Le libellé de l'instant.
const INSTANT: &str = "Instant (s)";
/// Ce que le champ vide dit.
const FOLLOWS: &str = "tête de lecture";
/// Le bouton qui y écrit la tête de lecture.
const PLAYHEAD: &str = "Tête de lecture";
/// Le libellé du titre.
const HEADLINE: &str = "Titre";
/// Ce que le champ vide dit.
const UNTITLED: &str = "sans titre, l'image seule";
/// Le libellé du modèle.
const LOOK: &str = "Modèle";
/// Ce que la carte dit d'un instant illisible.
const UNREAD: &str = "Instant illisible : écris des secondes, 1,5 par exemple.";

/// La carte : cochée ou non, ce qui y est tapé et choisi, et ce que la
/// relecture lui prête — la tête de lecture, le cadre, l'image du
/// moniteur et les polices.
#[derive(Default)]
pub(in crate::window) struct Covering {
    wanted: bool,
    instant: String,
    title: String,
    preset: Option<TextPreset>,
    playhead: Option<Timecode>,
    frame: (u32, u32),
    shown: Option<TextureHandle>,
    sketch: Sketch,
}

// À la main : une texture d'egui n'écrit rien d'elle-même.
impl std::fmt::Debug for Covering {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Covering")
            .field("wanted", &self.wanted)
            .field("instant", &self.instant)
            .field("title", &self.title)
            .field("preset", &self.preset)
            .finish_non_exhaustive()
    }
}

impl Covering {
    /// Ce que la relecture prête à la carte : la tête de lecture, le cadre
    /// du projet, l'image du moniteur et les polices des titres.
    pub(in crate::window) fn read(
        &mut self,
        playhead: Timecode,
        frame: Resolution,
        (shown, fonts): (Option<TextureHandle>, Option<Arc<FontIndex>>),
    ) {
        self.playhead = Some(playhead);
        self.frame = (frame.width, frame.height);
        self.shown = shown;
        self.sketch.fonts(fonts);
    }

    /// La couverture demandée, `Ok(None)` sans la case ; l'instant
    /// illisible en refus.
    pub(super) fn order(&self) -> Result<Option<CoverOrder>, &'static str> {
        if !self.wanted {
            return Ok(None);
        }
        let at = if self.instant.trim().is_empty() {
            self.playhead.unwrap_or(Timecode::ZERO)
        } else {
            read_seconds(self.instant.trim()).ok_or(UNREAD)?
        };
        Ok(Some(CoverOrder {
            at,
            title: self.title.clone(),
            preset: self.preset(),
        }))
    }

    /// La carte sous le préréglage d'export `preset`, ses champs fermés
    /// pendant un rendu.
    pub(super) fn show(&mut self, ui: &mut Ui, preset: Option<&str>, free: bool) {
        ui.separator();
        let boxed = Checkbox::new(&mut self.wanted, RichText::new(TITLE).strong());
        ui.add_enabled(free, boxed).on_hover_text(HINT);
        if !self.wanted {
            return;
        }
        ui.add_enabled_ui(free, |ui| self.fields(ui));
        let network = preset.and_then(Network::from_preset);
        let title = (self.title.trim(), self.preset());
        ui.vertical_centered(|ui| {
            self.sketch
                .show(ui, (self.frame, network), (title, self.shown.as_ref()));
            if let Some(network) = network.filter(|network| network.safe_area().h < 100) {
                let veiled = format!("En gris : sous l'interface de {}", network.name());
                ui.label(RichText::new(veiled).color(MUTED).size(DETAIL));
            }
        });
        if self.order().is_err() {
            ui.label(RichText::new(UNREAD).color(TOLD));
        }
    }

    /// L'instant, le titre et le modèle.
    fn fields(&mut self, ui: &mut Ui) {
        Grid::new("couverture")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                let label = ui.label(RichText::new(INSTANT).color(MUTED));
                ui.horizontal(|ui| {
                    let field = TextEdit::singleline(&mut self.instant)
                        .hint_text(FOLLOWS)
                        .desired_width(120.0);
                    ui.add(field).labelled_by(label.id);
                    if ui.small_button(PLAYHEAD).clicked() {
                        self.instant = shown_seconds(self.playhead.unwrap_or(Timecode::ZERO));
                    }
                });
                ui.end_row();
                let label = ui.label(RichText::new(HEADLINE).color(MUTED));
                let field = TextEdit::singleline(&mut self.title)
                    .hint_text(UNTITLED)
                    .desired_width(220.0);
                ui.add(field).labelled_by(label.id);
                ui.end_row();
                ui.label(RichText::new(LOOK).color(MUTED));
                self.looks(ui);
                ui.end_row();
            });
    }

    /// Le modèle du titre, parmi les huit.
    fn looks(&mut self, ui: &mut Ui) {
        let mut chosen = self.preset();
        ComboBox::from_id_salt("modele-couverture")
            .selected_text(thumb::name(chosen))
            .show_ui(ui, |ui| {
                for preset in TextPreset::ALL {
                    ui.selectable_value(&mut chosen, preset, thumb::name(preset));
                }
            });
        self.preset = Some(chosen);
    }

    /// Le modèle choisi, l'étiquette par défaut.
    fn preset(&self) -> TextPreset {
        self.preset.unwrap_or(TextPreset::Badge)
    }
}
