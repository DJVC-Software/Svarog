//! Le formulaire qui ajoute un serveur MCP : son nom, puis son adresse
//! HTTP (et un jeton s'il en demande un), ou sa commande.
//!
//! **Une commande se coupe aux espaces, rien de plus** : aucun shell ne lit
//! la ligne, ni guillemets, ni variables, ni redirections. Ses arguments se
//! montrent un par bloc avant l'ajout, tels qu'ils seront lancés.

use egui::{RichText, TextEdit, Ui};

use crate::provider::desk::Providers;
use crate::provider::mcp::Reach;
use crate::window::style;

/// Ce que le formulaire tape.
#[derive(Debug, Default)]
pub(crate) struct ServerDraft {
    /// Vrai pour une commande, faux pour une adresse.
    by_command: bool,
    name: String,
    url: String,
    token: String,
    command: String,
    refused: Option<String>,
}

impl ServerDraft {
    /// Ce que le formulaire joint.
    fn reach(&self) -> Reach {
        if self.by_command {
            Reach::Command(self.command.split_whitespace().map(str::to_owned).collect())
        } else {
            Reach::Url(self.url.trim().to_owned())
        }
    }
}

impl Providers {
    /// Le formulaire d'ajout d'un serveur MCP.
    pub(super) fn add_form(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Ajouter un serveur MCP").strong());
        ui.label(
            RichText::new(
                "Svarog lit ses outils et retient ceux qui rendent du texte, un son ou une image.",
            )
            .color(style::MUTED),
        );
        let draft = &mut self.drafts.server;
        ui.horizontal(|ui| {
            ui.radio_value(&mut draft.by_command, false, "Par adresse HTTP");
            ui.radio_value(&mut draft.by_command, true, "Par commande");
        });
        ui.horizontal(|ui| {
            ui.label("Nom");
            ui.add(
                TextEdit::singleline(&mut draft.name)
                    .desired_width(160.0)
                    .hint_text("sons"),
            );
        });
        if draft.by_command {
            command(ui, draft);
        } else {
            address(ui, draft);
        }
        if let Some(refused) = &draft.refused {
            ui.label(RichText::new(refused).color(style::TOLD));
        }
        if ui.button("Ajouter le serveur").clicked() {
            self.add_drafted();
        }
    }

    /// Ajoute le serveur du formulaire, ou dit pourquoi non.
    fn add_drafted(&mut self) {
        let draft = &self.drafts.server;
        let (name, reach, token) = (draft.name.clone(), draft.reach(), draft.token.clone());
        let token = if draft.by_command {
            String::new()
        } else {
            token
        };
        match self.add_server(&name, reach, &token) {
            Ok(()) => self.drafts.server = ServerDraft::default(),
            Err(refusal) => self.drafts.server.refused = Some(refusal.to_string()),
        }
    }
}

/// L'adresse et le jeton.
fn address(ui: &mut Ui, draft: &mut ServerDraft) {
    ui.horizontal(|ui| {
        ui.label("Adresse");
        ui.add(
            TextEdit::singleline(&mut draft.url)
                .desired_width(320.0)
                .hint_text("https://exemple.org/mcp"),
        );
    });
    ui.horizontal(|ui| {
        ui.label("Jeton");
        ui.add(
            TextEdit::singleline(&mut draft.token)
                .password(true)
                .desired_width(220.0)
                .hint_text("facultatif, gardé au trousseau"),
        );
    });
}

/// La commande, et ses arguments tels qu'ils seront lancés.
fn command(ui: &mut Ui, draft: &mut ServerDraft) {
    ui.horizontal(|ui| {
        ui.label("Commande");
        ui.add(
            TextEdit::singleline(&mut draft.command)
                .desired_width(320.0)
                .hint_text("/usr/bin/serveur --stdio"),
        );
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Lancée sans shell :").color(style::MUTED));
        for arg in draft.command.split_whitespace() {
            ui.label(RichText::new(arg).monospace().color(crate::look::ACCENT));
        }
    });
}
