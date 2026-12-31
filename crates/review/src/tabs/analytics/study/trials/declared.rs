//! Les essais en cours (SV-462) : où en est chacun, la variante du
//! prochain post, et son verdict aux contrôles annoncés d'avance, avec
//! les mots de SV-457.

use std::fmt::Write as _;

use egui::{Label, RichText, Ui};

use super::super::interval::{badge, strip};
use super::super::named::{self, times};
use super::{Act, Desk, small};
use crate::insight::catalog::Catalog;
use crate::insight::engine::trial::{Arm, Kind, Outcome, Plan, Verdict, judge};
use crate::insight::engine::{Study, Trait};
use crate::tabs::analytics::view::{BAD, GOOD};
use crate::window::style;

/// Les variantes à venir montrées.
const AHEAD: usize = 8;

/// Les essais déclarés, du plus ancien au plus récent.
pub(super) fn show(ui: &mut Ui, desk: &mut Desk<'_>, study: &Study, catalog: &Catalog) {
    if let Some((good, said)) = &desk.lab.told {
        let ink = if *good { style::MUTED } else { style::TOLD };
        ui.label(RichText::new(said).size(style::DETAIL).color(ink));
    }
    let plans = &desk.lab.trials.plans;
    if plans.is_empty() {
        return;
    }
    style::heading(ui, "Essais en cours");
    for (rank, plan) in plans.iter().enumerate() {
        let outcome = judge(plan, &study.samples);
        let account = (desk.accounts.iter())
            .find(|a| a.id == plan.account)
            .map_or(plan.account.as_str(), |a| a.name.as_str());
        ui.label(RichText::new(title(catalog, plan, account)).color(style::BRIGHT));
        ui.label(small(&progress(catalog, plan, &outcome)));
        said(ui, catalog, plan, &outcome);
        if ui
            .button(format!("Arrêter l'essai ({})", rank + 1))
            .clicked()
        {
            desk.act = Some(Act::Stop(rank));
        }
        ui.add_space(6.0);
    }
}

/// Le nom d'une variante.
fn level(catalog: &Catalog, plan: &Plan, arm: Arm) -> String {
    let level = plan.levels[usize::from(arm == Arm::B)].clone();
    named::level(
        catalog,
        &Trait {
            factor: plan.factor,
            level,
        },
    )
}

/// « Accroche : A « Question » contre B « Affirmation » · compte ».
fn title(catalog: &Catalog, plan: &Plan, account: &str) -> String {
    let how = match plan.kind {
        Kind::Order => "blocs ABBA",
        Kind::Reels => "paires de Trial Reels",
    };
    format!(
        "{} : A « {} » contre B « {} » · {account} · {how}, pour voir {}",
        plan.factor.name(),
        level(catalog, plan, Arm::A),
        level(catalog, plan, Arm::B),
        times(plan.target),
    )
}

/// Les posts marqués, la variante du prochain, l'ordre à venir.
fn progress(catalog: &Catalog, plan: &Plan, outcome: &Outcome) -> String {
    let mut said = format!("{} posts marqués sur {}", outcome.marked, plan.planned());
    if let Some(next) = plan.next() {
        let ahead: Vec<&str> = (plan.order().iter().skip(plan.posts.len()).take(AHEAD))
            .map(|arm| if *arm == Arm::A { "A" } else { "B" })
            .collect();
        // Écrire dans une `String` n'échoue pas.
        let _ = write!(
            said,
            " · prochain post : variante {}, « {} » · puis {}",
            if next == Arm::A { "A" } else { "B" },
            level(catalog, plan, next),
            ahead.join(" ")
        );
    }
    if outcome.astray > 0 {
        let _ = write!(
            said,
            " · {} posts ne portent pas la variante prévue : jugés comme prévus",
            outcome.astray
        );
    }
    said
}

/// Le verdict.
fn said(ui: &mut Ui, catalog: &Catalog, plan: &Plan, outcome: &Outcome) {
    match outcome.verdict {
        Verdict::Waiting { more, young } => {
            let line = waiting(more, young, outcome.look);
            ui.label(RichText::new(line).color(style::MUTED));
        }
        Verdict::Found {
            ratio,
            word,
            blocks,
        } => {
            let ink = if ratio.effect >= 1.0 { GOOD } else { BAD };
            ui.horizontal(|ui| {
                strip(ui, &ratio, ink);
                ui.add_space(4.0);
                badge(ui, word, ink);
                let line = format!(
                    "« {} » cause {} des vues de « {} », essai randomisé sur {blocks} blocs \
                     (p = {}) : l'ordre tiré au hasard écarte ce qui irait avec l'une ou \
                     l'autre.",
                    level(catalog, plan, Arm::B),
                    times(ratio.effect),
                    level(catalog, plan, Arm::A),
                    decimal(ratio.p),
                );
                ui.add(Label::new(RichText::new(line).color(style::BRIGHT)).wrap());
            });
        }
        Verdict::Nothing { ratio } => {
            let line = format!(
                "Pas d'écart prouvé sur les {} posts prévus : B fait entre {} et {} des vues \
                 de A à 95 %. Un écart de {} aurait été vu 8 fois sur 10.",
                plan.planned(),
                times(ratio.low),
                times(ratio.high),
                times(plan.target),
            );
            ui.label(RichText::new(line).color(style::MUTED));
        }
    }
}

/// « Pas encore concluant, il faut N posts de plus », et le dernier
/// contrôle passé.
fn waiting(more: usize, young: usize, look: Option<(usize, f64)>) -> String {
    let mut line = if more > 0 {
        format!("Pas encore concluant, il faut {more} posts de plus.")
    } else {
        "Pas encore concluant : tous les posts sont publiés.".to_owned()
    };
    if young > 0 {
        let _ = write!(line, " {young} posts attendent leurs vues à J+7.");
    }
    if let Some((blocks, p)) = look {
        let _ = write!(
            line,
            " Contrôle à {blocks} blocs : p = {}, il fallait moins de 0,001 avant la fin.",
            decimal(p)
        );
    }
    line
}

/// Une p-valeur à trois décimales, à la française.
fn decimal(p: f64) -> String {
    format!("{p:.3}").replace('.', ",")
}
