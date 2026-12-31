//! La File d'attente de Diffusion (SV-372, SV-409) : les posts que les
//! connecteurs rendent, en deux cartes, ceux qui attendent (programmés, à valider, en
//! échec), supprimables, puis ceux qui sont partis ; du plus récent au plus
//! ancien dans chacune.

use egui::{Button, Grid, RichText, Ui};

use super::Accounts;
use super::view::GOOD;
use crate::buffer::stamp;
use crate::connector::{Capability, Connectors, Keychain};
use crate::publish::{Desk, Queued};
use crate::window::style;

/// Les caractères d'un texte de post montrés dans la liste.
const EXCERPT: usize = 60;

/// Les deux cartes.
pub(super) fn show(ui: &mut Ui, accounts: &mut Accounts, keys: &Keychain, desk: &Desk) {
    let (waiting, gone): (Vec<&Queued>, Vec<&Queued>) =
        desk.posts.iter().partition(|post| post.deletable());
    let idle = accounts.deleting.is_none();
    let connectors = accounts.relay.connectors().clone();
    let coming = Section {
        title: "À venir",
        empty: "Aucun post programmé.",
        posts: &waiting,
        idle,
        connectors: &connectors,
    };
    let deleted = card(ui, desk, &coming);
    ui.add_space(12.0);
    let sent = Section {
        title: "Publiés",
        empty: "Aucun post envoyé.",
        posts: &gone,
        idle,
        connectors: &connectors,
    };
    card(ui, desk, &sent);
    if let Some(post) = deleted {
        accounts.delete(keys, post);
    }
}

/// Une carte de posts.
struct Section<'s, 'a> {
    title: &'static str,
    /// Ce qu'elle dit sans post.
    empty: &'static str,
    posts: &'s [&'a Queued],
    /// Vrai si aucune suppression n'est en vol.
    idle: bool,
    /// Ceux qui savent, ou non, supprimer un post.
    connectors: &'s Connectors,
}

/// La carte de `section` ; le post dont on demande la suppression.
fn card<'a>(ui: &mut Ui, desk: &Desk, section: &Section<'_, 'a>) -> Option<&'a Queued> {
    let Section {
        title,
        empty,
        posts,
        ..
    } = *section;
    let mut deleted = None;
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, &format!("{title} · {}", posts.len()));
        if posts.is_empty() {
            ui.label(RichText::new(empty).color(style::MUTED));
        }
        Grid::new(("posts-suivis", title))
            .num_columns(5)
            .spacing([18.0, 10.0])
            .striped(true)
            .show(ui, |ui| {
                for post in posts {
                    ui.label(
                        RichText::new(post.at.map(stamp).unwrap_or_default()).color(style::MUTED),
                    );
                    ui.label(RichText::new(name_of(desk, &post.channel)).strong());
                    status(ui, post);
                    ui.label(excerpt(&post.text));
                    if post.deletable() && delete(ui, section, post) {
                        deleted = Some(*post);
                    }
                    ui.end_row();
                }
            });
    });
    deleted
}

/// Le bouton Supprimer de `post` ; vrai s'il est cliqué. Grisé, avec sa
/// raison, si son connecteur ne sait pas supprimer.
fn delete(ui: &mut Ui, section: &Section<'_, '_>, post: &Queued) -> bool {
    let plugged = section.connectors.get(&post.connector);
    let lack = plugged.and_then(|plugged| plugged.card.lack(Capability::Delete));
    let enabled = section.idle && lack.is_none();
    let button = ui.add_enabled(enabled, Button::new("Supprimer"));
    match lack {
        Some(why) => button.on_disabled_hover_text(why).clicked(),
        None => button.clicked(),
    }
}

/// Le sort d'un post, et pourquoi il a échoué.
fn status(ui: &mut Ui, post: &Queued) {
    let color = match post.status.as_str() {
        "sent" => GOOD,
        "error" => style::TOLD,
        _ => style::MUTED,
    };
    let response = ui.label(RichText::new(post.label()).color(color));
    if !post.reason.is_empty() {
        response.on_hover_text(&post.reason);
    }
}

/// Le nom du compte `channel`, ou son identifiant s'il n'est plus relié.
fn name_of<'a>(desk: &'a Desk, channel: &'a str) -> &'a str {
    let account = desk.accounts.iter().find(|account| account.id == channel);
    account.map_or(channel, |account| account.name.as_str())
}

/// Le début de `text`, sur une ligne.
fn excerpt(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let mut cut: String = line.chars().take(EXCERPT).collect();
    if line.chars().count() > EXCERPT || text.lines().count() > 1 {
        cut.push('…');
    }
    cut
}
