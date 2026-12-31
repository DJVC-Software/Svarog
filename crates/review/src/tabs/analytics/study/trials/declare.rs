//! Déclarer un essai (SV-462) : d'un clic depuis « quoi essayer
//! ensuite », ou en choisissant un facteur et ses deux variantes.

use std::collections::BTreeMap;

use egui::{ComboBox, RichText, Ui};

use super::super::named;
use super::{Act, Desk, Noise, Owned, small};
use crate::buffer::Account;
use crate::insight::catalog::Catalog;
use crate::insight::engine::trial::Kind;
use crate::insight::engine::trial::next::{Proposal, decidable};
use crate::insight::engine::{Factor, Study, Trait};
use crate::window::style;

/// Le compte visé, son bruit et la façon de publier.
pub(in crate::tabs::analytics) struct Context<'a> {
    pub account: &'a Account,
    pub noise: Option<&'a Noise>,
    pub kind: Kind,
}

/// L'essai qu'on compose à la main.
#[derive(Debug, Default)]
pub(in crate::tabs::analytics) struct Draft {
    factor: Option<Factor>,
    levels: [Option<String>; 2],
}

/// « Quoi essayer ensuite » : au plus trois essais, chacun avec ce qu'il
/// apprendrait et son bouton.
pub(super) fn proposals(
    ui: &mut Ui,
    desk: &mut Desk<'_>,
    study: &Study,
    (catalog, context): (&Catalog, &Context<'_>),
) {
    style::heading(ui, "Quoi essayer ensuite");
    if study.proposals.is_empty() {
        let said = "Rien à proposer : aucun facteur où un essai aurait au moins 2 chances sur 10 \
                    de trouver un écart d'au moins 15 % encore inconnu. Le modèle en sait déjà \
                    assez, ou il lui manque des posts (au moins 20 comparables).";
        ui.label(small(said));
        ui.add_space(6.0);
        return;
    }
    for (rank, proposal) in study.proposals.iter().enumerate() {
        ui.horizontal(|ui| {
            let line = RichText::new(learned(catalog, proposal)).color(style::BRIGHT);
            ui.add(egui::Label::new(line).wrap());
        });
        let able = context.noise.is_some();
        let button = format!("Déclarer cet essai ({})", rank + 1);
        if ui.add_enabled(able, egui::Button::new(button)).clicked() {
            declare(desk, context, proposal.factor, proposal.levels.clone());
        }
    }
    ui.add_space(6.0);
}

/// Ce qu'un essai proposé apprendrait.
fn learned(catalog: &Catalog, proposal: &Proposal) -> String {
    let name = |level: &String| {
        named::level(
            catalog,
            &Trait {
                factor: proposal.factor,
                level: level.clone(),
            },
        )
    };
    let [lead, chase] = &proposal.levels;
    format!(
        "{} : « {} » contre « {} » — on ne sait pas encore lequel fait mieux ({} chances sur \
         10 pour « {} ») ; {} chances sur 10 qu'ils s'écartent d'au moins 15 %.",
        proposal.factor.name(),
        name(lead),
        name(chase),
        tenths(proposal.ahead),
        name(lead),
        tenths(proposal.apart),
    )
}

/// Une probabilité en dixièmes, arrondie.
fn tenths(chance: f64) -> String {
    format!("{:.0}", (chance * 10.0).round())
}

/// Le facteur, ses deux variantes et le bouton.
pub(super) fn form(
    ui: &mut Ui,
    desk: &mut Desk<'_>,
    study: &Study,
    (catalog, context): (&Catalog, &Context<'_>),
) {
    style::heading(ui, "Déclarer un essai");
    let levels = seen_levels(study);
    let draft = &mut desk.form.draft;
    ui.horizontal(|ui| menus(ui, draft, &levels, catalog));
    let ready = match (draft.factor, &draft.levels) {
        (Some(factor), [Some(a), Some(b)]) if a != b => Some((factor, [a.clone(), b.clone()])),
        _ => None,
    };
    let able = ready.is_some() && context.noise.is_some();
    if ui
        .add_enabled(able, style::primary("Déclarer l'essai"))
        .clicked()
        && let Some((factor, chosen)) = ready
    {
        declare(desk, context, factor, chosen);
        desk.form.draft = Draft::default();
    }
    ui.add_space(6.0);
}

/// Les menus du facteur et des deux variantes.
fn menus(
    ui: &mut Ui,
    draft: &mut Draft,
    levels: &BTreeMap<Factor, Vec<String>>,
    catalog: &Catalog,
) {
    let shown = draft.factor.map_or("Facteur", Factor::name);
    ComboBox::from_id_salt("essai-facteur")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for factor in levels.keys() {
                ui.selectable_value(&mut draft.factor, Some(*factor), factor.name());
            }
        });
    let choices = draft
        .factor
        .and_then(|f| levels.get(&f))
        .cloned()
        .unwrap_or_default();
    for level in &mut draft.levels {
        if level.as_ref().is_some_and(|l| !choices.contains(l)) {
            *level = None;
        }
    }
    for (rank, arm) in ["A", "B"].into_iter().enumerate() {
        let menu = (arm, &mut draft.levels[rank]);
        variant(ui, menu, &choices, (draft.factor, catalog));
    }
}

/// Le menu d'une variante.
fn variant(
    ui: &mut Ui,
    (arm, value): (&str, &mut Option<String>),
    choices: &[String],
    (factor, catalog): (Option<Factor>, &Catalog),
) {
    let name = |level: &String| {
        factor.map_or_else(String::new, |factor| {
            named::level(
                catalog,
                &Trait {
                    factor,
                    level: level.clone(),
                },
            )
        })
    };
    let shown = value.as_ref().map_or_else(
        || format!("Variante {arm}"),
        |l| format!("{arm} : {}", name(l)),
    );
    ComboBox::from_id_salt(("essai-variante", arm))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for level in choices {
                ui.selectable_value(value, Some(level.clone()), name(level));
            }
        });
}

/// Les niveaux que portent les posts, pour chaque facteur qu'on décide,
/// les plus portés d'abord.
fn seen_levels(study: &Study) -> BTreeMap<Factor, Vec<String>> {
    let mut counts: BTreeMap<Factor, BTreeMap<String, usize>> = BTreeMap::new();
    for found in study.samples.iter().flat_map(|s| &s.traits) {
        if decidable(found.factor) {
            *counts
                .entry(found.factor)
                .or_default()
                .entry(found.level.clone())
                .or_default() += 1;
        }
    }
    counts
        .into_iter()
        .filter(|(_, levels)| levels.len() >= 2)
        .map(|(factor, levels)| {
            let mut levels: Vec<(String, usize)> = levels.into_iter().collect();
            levels.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            (factor, levels.into_iter().map(|(level, _)| level).collect())
        })
        .collect()
}

/// Demande la déclaration de l'essai.
fn declare(desk: &mut Desk<'_>, context: &Context<'_>, factor: Factor, levels: [String; 2]) {
    let Some(noise) = context.noise else {
        return;
    };
    desk.act = Some(Act::Declare(Owned {
        account: context.account.id.clone(),
        factor,
        levels,
        target: desk.form.target,
        noise: noise.sigma,
        kind: context.kind,
    }));
}
