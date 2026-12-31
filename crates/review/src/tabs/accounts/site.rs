//! La section Site Svarog de Réglages (SV-372) : l'adresse du site, et la
//! clé du PC qu'il a donnée, collée dans un champ masqué. Une clé gardée
//! ne se montre plus : la section dit seulement qu'elle l'est.

use egui::{RichText, TextEdit, Ui};

use super::Accounts;
use crate::window::style;

impl Accounts {
    /// La section, dans la page Réglages.
    pub(in crate::tabs) fn settings(&mut self, ui: &mut Ui) {
        style::heading(ui, "Site Svarog");
        ui.label(
            RichText::new("Les fichiers publiés y sont déposés avec la clé du PC, pour que Buffer et les services les trouvent.")
                .color(style::MUTED),
        );
        ui.add_space(8.0);
        let (address, key) = &mut self.site_draft;
        ui.horizontal(|ui| {
            ui.label("Adresse");
            ui.add(TextEdit::singleline(address).desired_width(320.0));
        });
        let kept = if self.site.key().is_some() {
            "Clé du PC gardée"
        } else {
            "Aucune clé du PC"
        };
        ui.horizontal(|ui| {
            ui.label("Clé du PC");
            let field = TextEdit::singleline(key)
                .password(true)
                .hint_text("svm_…")
                .desired_width(320.0);
            ui.add(field);
        });
        ui.label(RichText::new(kept).color(style::MUTED));
        if ui.button("Enregistrer le site").clicked() {
            self.save_site();
        }
        if let Some(refusal) = self.site_refusal {
            ui.label(RichText::new(refusal.to_string()).color(style::TOLD));
        }
    }

    /// Garde l'adresse et la clé saisies, ou dit pourquoi elles ne le sont
    /// pas.
    fn save_site(&mut self) {
        let (address, key) = &mut self.site_draft;
        match self.site.set(address, key) {
            Ok(()) => {
                key.clear();
                self.site.address().clone_into(address);
                self.site_refusal = None;
                self.site_changed = true;
            }
            Err(refusal) => self.site_refusal = Some(refusal),
        }
    }
}
