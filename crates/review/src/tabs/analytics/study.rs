//! La vue Analyse de Diffusion (SV-437) : ce qui marche dans ce qu'on
//! publie. En tête, ce qui marche maintenant et ce qu'il faut essayer ;
//! puis les meilleurs créneaux, les posts et le détail de chacun ; enfin
//! la niche des comptes et l'étiquetage (SV-438). Le moteur (SV-436)
//! tourne quand les posts, leurs étiquettes ou le catalogue changent.

mod described;
mod detail;
mod early;
mod filters;
mod gestures;
mod headline;
pub(super) mod imports;
mod interval;
pub(super) mod lab;
mod model;
mod named;
mod opening;
mod regime;
mod report;
mod retained;
mod slots;
mod starting;
mod table;
mod tagging;
mod trials;
mod watched;

use egui::{Button, RichText, Ui};

use super::Analytics;
use super::curve::Mark;
use crate::buffer::Account;
use crate::insight::engine::{PROOF, Study, study};
use crate::insight::traits::samples;
use crate::insight::{self, Lessons};
use crate::window::style;
use table::{Look, Rows};

/// Le bouton du rapport.
pub(super) const REPORT: &str = "Rapport pour l'agent";

/// Ce qui fait changer l'analyse : les posts, leurs étiquettes et liens,
/// le catalogue.
type Stamp = (i64, usize, u64, u64);

/// Ce que la vue garde d'une image à l'autre.
#[derive(Debug, Default)]
pub(super) struct Shown {
    look: Look,
    network: Option<String>,
    cached: Option<(Stamp, Study)>,
    trial: trials::Form,
    /// L'import de la courbe de rétention d'un post (SV-464).
    retained: retained::Import,
}

/// La vue entière.
pub(super) fn show(ui: &mut Ui, analytics: &mut Analytics) {
    analytics.lab.refresh();
    head(ui);
    ui.add_space(12.0);
    let Some(at) = analytics.survey.as_ref().map(|survey| survey.at) else {
        empty(ui, analytics);
        return;
    };
    let study = studied(analytics, at);
    // Pris avant les gestes de l'image : une étiquette posée plus bas
    // relance l'analyse à l'image suivante.
    let key = stamp(analytics, at);
    report(ui, analytics, &study);
    ui.add_space(12.0);
    let rated = study
        .samples
        .iter()
        .filter(|s| s.relative.is_some())
        .count();
    if study.samples.is_empty() {
        note(
            ui,
            "Pas encore de post",
            "Aucun post publié sur les 90 derniers jours des comptes relevés.",
        );
    } else if rated < 2 * PROOF {
        let said = format!(
            "{rated} posts comparables à leur compte, sur {} relevés. Un post se compare par ses \
             vues à J+7 à la médiane des 20 d'avant de son compte dès qu'il en a 3, et pas avant \
             72 h ; un constat demande au moins {PROOF} posts de chaque côté. Continue de \
             publier : l'analyse se remplit seule.",
            study.samples.len()
        );
        note(ui, "Pas assez de données pour un constat", &said);
    } else {
        body(ui, analytics, &study, at);
    }
    ui.add_space(16.0);
    imports::show(ui, analytics);
    ui.add_space(12.0);
    tagging::show(ui, analytics);
    analytics.shown.cached = Some((key, study));
}

/// Le titre et ce que l'analyse lit.
fn head(ui: &mut Ui) {
    style::heading(ui, "Ce qui marche dans tes posts");
    let said = "Chaque post se compare à son propre compte, sur 90 jours, toutes niches \
                confondues puis par réseau et par niche. Buffer ne donne pas les tendances \
                extérieures (sons, sujets du moment) : l'analyse ne lit que tes posts.";
    ui.label(RichText::new(said).color(style::MUTED));
}

/// Sans relève (les clés manquantes sont dites par Diffusion) : pourquoi,
/// et quoi attendre.
fn empty(ui: &mut Ui, analytics: &Analytics) {
    let (title, said) = if analytics.pending.is_some() {
        ("Relève en cours…", "Les posts arrivent de Buffer.")
    } else {
        (
            "Aucune relève pour l'instant",
            "Buffer n'a rien rendu : la relève repart à la prochaine visite.",
        )
    };
    note(ui, title, said);
}

/// Une carte de phrase, pour les états sans constat.
fn note(ui: &mut Ui, title: &str, said: &str) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, title);
        ui.label(RichText::new(said).color(style::MUTED));
    });
}

/// Les constats de l'analyse à jour que le conseil avant publication
/// reprend (SV-439) ; aucun sans relève. L'analyse reste en cache pour
/// la vue.
pub(super) fn lessons(analytics: &mut Analytics) -> Lessons {
    let Some(at) = analytics.survey.as_ref().map(|survey| survey.at) else {
        return Lessons::default();
    };
    let study = studied(analytics, at);
    let taught = insight::lessons(&study);
    analytics.shown.cached = Some((stamp(analytics, at), study));
    taught
}

/// Les posts qui démarrent, pour la Vue d'ensemble (SV-459) ; l'analyse
/// reste en cache pour la vue Analyse.
pub(super) fn starting(ui: &mut Ui, analytics: &mut Analytics) {
    let Some(survey) = analytics.survey.as_ref() else {
        return;
    };
    let (at, accounts) = (survey.at, survey.accounts.clone());
    let study = studied(analytics, at);
    starting::show(ui, &study, &analytics.archive, &accounts);
    analytics.shown.cached = Some((stamp(analytics, at), study));
}

/// Les ruptures des comptes, pour la courbe de la Vue d'ensemble (SV-461) ;
/// l'analyse reste en cache pour la vue Analyse.
pub(super) fn marks(analytics: &mut Analytics) -> Vec<Mark> {
    let Some(survey) = analytics.survey.as_ref() else {
        return Vec::new();
    };
    let (at, accounts) = (survey.at, survey.accounts.clone());
    let study = studied(analytics, at);
    let marks = study
        .shifts
        .iter()
        .map(|shift| {
            let name = accounts
                .iter()
                .find(|account| account.id == shift.account)
                .map_or(shift.account.as_str(), |account| account.name.as_str());
            Mark {
                at: shift.at,
                label: format!("{name} {}", named::times(shift.factor)),
                said: format!("{name} : {}", regime::sentence(shift, at)),
            }
        })
        .collect();
    analytics.shown.cached = Some((stamp(analytics, at), study));
    marks
}

/// L'analyse à jour, recalculée seulement quand ce qu'elle lit a changé.
fn studied(analytics: &mut Analytics, at: i64) -> Study {
    let now = stamp(analytics, at);
    if let Some((then, study)) = analytics.shown.cached.take()
        && then == now
    {
        return study;
    }
    let accounts = analytics
        .survey
        .as_ref()
        .map(|s| s.accounts.as_slice())
        .unwrap_or_default();
    let study = study(
        samples(&analytics.archive, accounts, &analytics.lab.catalog),
        at,
    );
    analytics.lab.foresee(&study);
    analytics.lab.list_published(&analytics.archive, &study);
    // Les posts publiés depuis la déclaration d'un essai s'y marquent
    // (SV-462), au fil des relèves : seule une relève en apporte.
    if analytics.lab.trials.follow(&study.samples) {
        analytics.lab.keep_trials();
    }
    study
}

fn stamp(analytics: &Analytics, at: i64) -> Stamp {
    let archive = &analytics.archive;
    (
        at,
        archive.entries.len(),
        archive.revision,
        analytics.lab.generation,
    )
}

/// Le bouton du rapport, et ce qu'il a donné.
fn report(ui: &mut Ui, analytics: &mut Analytics, study: &Study) {
    ui.horizontal(|ui| {
        let able = !study.samples.is_empty();
        if ui.add_enabled(able, Button::new(REPORT)).clicked() {
            let text = report::write(study, &analytics.archive, &analytics.lab.catalog);
            analytics.lab.report(report::FILE, &text);
        }
        let said =
            "Un Markdown compact de l'analyse, à donner à l'agent pour une lecture plus fine.";
        ui.label(RichText::new(said).size(style::DETAIL).color(style::MUTED));
    });
    if let Some((good, said)) = &analytics.lab.reported {
        let ink = if *good { style::MUTED } else { style::TOLD };
        ui.label(RichText::new(said).size(style::DETAIL).color(ink));
    }
}

/// La carte des essais (SV-462), puis ce qu'elle a demandé.
fn trial(ui: &mut Ui, analytics: &mut Analytics, study: &Study, (accounts, at): (&[Account], i64)) {
    let mut desk = trials::Desk {
        lab: &analytics.lab,
        form: &mut analytics.shown.trial,
        accounts,
        at,
        act: None,
    };
    trials::card(ui, &mut desk, study, &analytics.lab.catalog);
    if let Some(act) = desk.act {
        trials::apply(&mut analytics.lab, act, at);
    }
}

/// Les cartes, la grille, le tableau et le détail du post ouvert.
fn body(ui: &mut Ui, analytics: &mut Analytics, study: &Study, at: i64) {
    let niches: Vec<String> = analytics.archive.labels.niches.values().cloned().collect();
    let accounts = analytics
        .survey
        .as_ref()
        .map(|s| s.accounts.clone())
        .unwrap_or_default();
    headline::show(ui, study, &analytics.lab.catalog, &niches);
    ui.add_space(16.0);
    described::show(ui, study, &analytics.lab.catalog);
    ui.add_space(16.0);
    regime::card(ui, study, (&analytics.lab.catalog, &accounts), at);
    opening::card(ui, study, &analytics.lab.catalog);
    gestures::card(ui, study, &analytics.lab.catalog);
    early::card(ui, &study.foresight);
    ui.add_space(16.0);
    trial(ui, analytics, study, (&accounts, at));
    slots::show(ui, &study.grids, &mut analytics.shown.network);
    ui.add_space(16.0);
    let archive = &analytics.archive;
    let text = |key: &str| {
        archive
            .entries
            .iter()
            .find(|e| e.key == key)
            .map(|e| e.post.sheet.text.clone())
            .unwrap_or_default()
    };
    let rows = Rows {
        samples: &study.samples,
        accounts: &accounts,
        catalog: &analytics.lab.catalog,
        text: &text,
    };
    table::show(ui, &rows, &mut analytics.shown.look, at);
    retained::opened(ui, analytics, study);
}
