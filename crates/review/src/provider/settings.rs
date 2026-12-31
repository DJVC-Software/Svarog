//! La section Fournisseurs de Réglages (SV-471) : une carte par
//! fournisseur connu, une par serveur MCP ajouté, et de quoi en ajouter
//! un, par son adresse ou par sa commande.
//!
//! **Une clé collée ne reste pas dans la fenêtre** : le champ se vide dès
//! qu'elle part au trousseau, ou qu'on l'annule.

mod server;

use std::collections::BTreeMap;

use egui::{RichText, Ui};

use super::card::{self, Gesture, Shown};
use super::catalog::{Known, MCP_BADGE};
use super::desk::{Providers, State};
use super::mcp::{self, Reach};
use crate::window::style;

pub(crate) use server::ServerDraft;

/// Ce que la section tape et dit entre deux images.
#[derive(Debug, Default)]
pub(crate) struct Drafts {
    /// Le champ de la clé, par compte, tant qu'il est ouvert.
    keys: BTreeMap<String, String>,
    /// Ce qu'un geste a refusé, par compte.
    refused: BTreeMap<String, String>,
    server: ServerDraft,
}

impl Providers {
    /// La section, dans une carte de Réglages.
    pub fn settings(&mut self, ui: &mut Ui) {
        self.settle();
        style::heading(ui, "Fournisseurs");
        ui.label(
            RichText::new(
                "Les services qui écrivent, disent, bruitent, composent ou dessinent pour le \
                 montage. Les clés vont dans le trousseau du système, jamais dans un fichier. \
                 Rien ne part sans un clic, et le premier envoi vers chacun se confirme.",
            )
            .color(style::MUTED),
        );
        if let Some(absent) = self.keyring.absent() {
            let told = format!(
                "Trousseau du système introuvable : {absent}. Les clés ne peuvent pas être \
                 gardées, et Svarog ne les écrit dans aucun fichier."
            );
            ui.label(RichText::new(told).color(style::TOLD));
        }
        ui.add_space(8.0);
        for known in Known::ALL {
            self.known(ui, known);
            ui.add_space(6.0);
        }
        let accounts: Vec<String> = self
            .book
            .servers
            .iter()
            .map(super::book::Server::account)
            .collect();
        for account in accounts {
            self.server_card(ui, &account);
            ui.add_space(6.0);
        }
        self.add_form(ui);
    }

    /// La carte de `known`.
    fn known(&mut self, ui: &mut Ui, known: Known) {
        let account = known.account();
        let missing = if known.remote() {
            self.keyring
                .absent()
                .map(|_| "trousseau introuvable".to_owned())
        } else {
            self.setup.local.is_none().then(|| {
                format!(
                    "{} absent du PATH : voix locale non installée",
                    super::local::PROGRAM
                )
            })
        };
        let shown = Shown {
            name: known.name(),
            badge: known.badge(),
            capabilities: known.capabilities(),
            plugged: self.book.plugged.contains(account),
            state: self.states.get(account),
            missing,
            lines: self.refused(account),
        };
        let key = self.drafts.keys.get_mut(account);
        let gesture = card::show(ui, &shown, key);
        self.answer(account, gesture, Some(known));
    }

    /// La carte du serveur MCP de `account`.
    fn server_card(&mut self, ui: &mut Ui, account: &str) {
        let Some(server) = self.server(account) else {
            return;
        };
        let mut lines = vec![match &server.reach {
            Reach::Url(url) => url.clone(),
            Reach::Command(command) => command.join(" · "),
        }];
        let state = self.states.get(account);
        let mut capabilities = Vec::new();
        if let Some(State::Ready(probe)) = state {
            capabilities = mcp::capabilities(probe);
            lines.extend(
                probe
                    .tools
                    .iter()
                    .map(|tool| format!("{} — {}", tool.title, tool.capability.name())),
            );
        }
        lines.extend(self.refused(account));
        let name = format!("Serveur MCP : {}", server.name);
        let shown = Shown {
            name: &name,
            badge: MCP_BADGE,
            capabilities: &capabilities,
            plugged: true,
            state,
            missing: None,
            lines,
        };
        let gesture = card::show(ui, &shown, None);
        self.answer(account, gesture, None);
    }

    /// Ce qu'un geste a refusé sur `account`, à montrer sous la carte.
    fn refused(&self, account: &str) -> Vec<String> {
        self.drafts
            .refused
            .get(account)
            .cloned()
            .into_iter()
            .collect()
    }

    /// Fait le geste `gesture` de la carte de `account`.
    fn answer(&mut self, account: &str, gesture: Option<Gesture>, known: Option<Known>) {
        let Some(gesture) = gesture else {
            return;
        };
        self.drafts.refused.remove(account);
        match (gesture, known) {
            (Gesture::Plug, Some(known)) if known.remote() => {
                self.drafts.keys.insert(account.to_owned(), String::new());
            }
            (Gesture::Plug | Gesture::Keep, Some(known)) => {
                let pasted = self.drafts.keys.remove(account).unwrap_or_default();
                if let Err(refusal) = self.plug(known, &pasted) {
                    self.drafts
                        .refused
                        .insert(account.to_owned(), refusal.to_string());
                    // Le champ reste ouvert, vide : on recolle sans rouvrir.
                    if known.remote() {
                        self.drafts.keys.insert(account.to_owned(), String::new());
                    }
                }
            }
            (Gesture::Cancel, _) => {
                self.drafts.keys.remove(account);
            }
            (Gesture::Unplug, _) => self.unplug(account),
            (Gesture::Try, _) => self.try_out(account),
            (Gesture::Plug | Gesture::Keep, None) => {}
        }
    }
}
