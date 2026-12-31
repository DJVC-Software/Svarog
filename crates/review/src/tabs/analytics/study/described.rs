//! « Décrit et démêlé » (SV-458) : les écarts facteur par facteur, mis en
//! regard de ce qu'ils deviennent quand le modèle tient compte des autres
//! facteurs. Quand les deux s'écartent, le facteur allait avec un autre :
//! c'est l'autre qui comptait.

use egui::{Grid, RichText, Ui};

use super::super::view::{BAD, GOOD};
use super::interval::{badge, strip};
use super::named::{self, times};
use crate::insight::catalog::Catalog;
use crate::insight::engine::{Factor, Finding, Study};
use crate::window::style;

/// Les lignes du tableau, au plus.
const ROWS: usize = 6;
/// En deçà, un effet démêlé se dit sans couleur.
const NEAR: f64 = 1.05;

/// La ligne qui dit la différence, sous le titre.
pub(super) const WHY: &str = "Décrit : un facteur à la fois, sans tenir compte des autres. \
                              Démêlé : son effet propre, toutes choses égales par ailleurs.";

/// La carte ; rien sans écart décrit.
pub(super) fn show(ui: &mut Ui, study: &Study, catalog: &Catalog) {
    let rows: Vec<&Finding> = study
        .findings
        .iter()
        .chain(&study.leads)
        .filter(|f| f.scope.niche.is_none() && f.found.factor != Factor::Word)
        // Seuls les niveaux que le modèle a pesés se mettent en regard : un
        // hashtag toujours posé avec un autre n'a pas de colonne à lui.
        .filter(|f| estimate(study, f).is_some())
        .take(ROWS)
        .collect();
    if rows.is_empty() {
        return;
    }
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Décrit et démêlé");
        ui.label(RichText::new(WHY).size(style::DETAIL).color(style::MUTED));
        ui.add_space(6.0);
        Grid::new("décrit-démêlé")
            .num_columns(4)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                for column in ["", "Décrit", "Démêlé", ""] {
                    ui.label(
                        RichText::new(column)
                            .size(style::DETAIL)
                            .color(style::MUTED),
                    );
                }
                ui.end_row();
                for described in rows {
                    row(ui, study, catalog, described);
                    ui.end_row();
                }
            });
        ui.add_space(4.0);
        ui.label(
            RichText::new(footnote(study))
                .size(style::DETAIL)
                .color(style::MUTED),
        );
    });
}

/// Un niveau : son nom, l'écart décrit, l'effet démêlé et sa barre.
fn row(ui: &mut Ui, study: &Study, catalog: &Catalog, described: &Finding) {
    let mut name = format!(
        "{} : {}",
        described.found.factor.name(),
        named::level(catalog, &described.found)
    );
    let scope = named::scope(catalog, &described.scope);
    if !scope.is_empty() {
        name = format!("{name} · {scope}");
    }
    let Some(estimate) = estimate(study, described) else {
        return;
    };
    ui.label(RichText::new(name).color(style::BRIGHT));
    ui.label(RichText::new(times(described.ratio.effect)).color(style::MUTED));
    // Démêlé à moins de 5 % de ×1 : rien qui se voie, rien qui se colore.
    let ink = match estimate.ratio.effect {
        effect if (1.0 / NEAR..NEAR).contains(&effect) => style::MUTED,
        effect if effect >= 1.0 => GOOD,
        _ => BAD,
    };
    ui.label(
        RichText::new(times(estimate.ratio.effect))
            .strong()
            .color(ink),
    );
    ui.horizontal(|ui| {
        strip(ui, &estimate.ratio, ink);
        if let Some(word) = said(study, estimate) {
            ui.add_space(4.0);
            badge(ui, word, ink);
        }
    });
}

/// Le mot de l'effet démêlé, s'il est retenu ou piste.
fn said(study: &Study, estimate: &Finding) -> Option<crate::insight::engine::Word> {
    let model = &study.model;
    (model.effects.iter().chain(&model.leads))
        .find(|e| e.scope == estimate.scope && e.found == estimate.found)
        .and_then(|e| e.word)
}

/// L'effet démêlé du même niveau, au même découpage.
fn estimate<'a>(study: &'a Study, described: &Finding) -> Option<&'a Finding> {
    (study.model.estimates.iter())
        .find(|e| e.scope == described.scope && e.found == described.found)
}

/// Ce que le modèle a pesé, en une ligne.
fn footnote(study: &Study) -> String {
    let model = &study.model;
    if model.posts == 0 {
        return "Le modèle attend 20 posts comparables à leur compte pour démêler.".to_owned();
    }
    format!(
        "Démêlé sur {} posts, tous les facteurs ensemble ; un post seul s'écarte d'en général {} \
         de ce que ses facteurs annoncent.",
        model.posts,
        times(model.noise.exp()),
    )
}
