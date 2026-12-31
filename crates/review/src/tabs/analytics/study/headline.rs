//! Les deux cartes de tête de l'Analyse (SV-437, SV-457, SV-458) : « Ce
//! qui marche maintenant », trois à cinq effets démêlés par le modèle avec
//! leur preuve, et « À essayer », les suggestions déduites de ces effets
//! puis des idées du catalogue jamais essayées. Chaque ligne montre son effet, son
//! mot (« probable », « solide ») et sa barre d'incertitude ; une
//! suggestion dit aussi ce qu'un post seul peut faire.

use std::collections::BTreeSet;

use egui::{Label, RichText, Ui};

use super::super::view::{BAD, GOOD};
use super::interval::{badge, strip};
use super::named::{self, times};
use crate::insight::catalog::{Catalog, Entry};
use crate::insight::engine::{Factor, Finding, OUT_OF_TEN, Ratio, Study, Trend, Word};
use crate::window::style;

/// Les constats de tête, au plus.
const SHOWN: usize = 5;
/// Les idées du catalogue, au plus.
const IDEAS: usize = 3;

/// Une ligne à montrer : l'effet, la phrase, sa preuve et son mot, et
/// pour une suggestion ce qu'un post seul peut faire.
struct Line {
    ratio: Ratio,
    word: Option<Word>,
    said: String,
    proof: String,
    alone: Option<String>,
}

/// Les deux cartes, côte à côte.
pub(super) fn show(ui: &mut Ui, study: &Study, catalog: &Catalog, niches: &[String]) {
    ui.columns(2, |columns| {
        if let [left, right] = columns {
            style::card().show(left, |ui| {
                ui.set_min_width(ui.available_width());
                style::heading(ui, "Ce qui marche maintenant");
                tally(ui, study);
                lines(ui, &now(study, catalog), NONE_NOW);
            });
            style::card().show(right, |ui| {
                ui.set_min_width(ui.available_width());
                style::heading(ui, "À essayer");
                // Deux découpages peuvent donner la même phrase (une niche
                // et tous les réseaux) : la plus forte, venue la première,
                // suffit.
                let mut said = BTreeSet::new();
                let advice: Vec<Line> = study
                    .advice
                    .iter()
                    .map(|advice| (advice, named::advice(catalog, advice)))
                    .filter(|(_, phrase)| said.insert(phrase.clone()))
                    .map(|(advice, phrase)| {
                        let mut line = line(&advice.finding, phrase);
                        line.alone = Some(alone(&advice.finding));
                        line
                    })
                    .collect();
                lines(ui, &advice, NONE_ADVICE);
                ideas(ui, study, catalog, niches);
            });
        }
    });
}

/// « 312 écarts testés, 9 retenus » : ce que le hasard a pu donner.
fn tally(ui: &mut Ui, study: &Study) {
    let said = format!("{} écarts testés, {} retenus", study.tested, study.retained);
    let why = "Tous les écarts comparés comptent, ceux du modèle compris : parmi ceux qui sont \
               retenus, on s'attend à au plus un sur dix sorti par hasard (Benjamini-Hochberg). Un \
               effet dit « va avec », jamais « fait » : ce sont des corrélations.";
    let said = format!("Démêlé : chaque effet à autres facteurs égaux · {said}");
    ui.label(RichText::new(said).size(style::DETAIL).color(style::MUTED))
        .on_hover_text(why);
    ui.add_space(6.0);
}

/// La ligne d'un constat, dite `said`.
fn line(finding: &Finding, said: String) -> Line {
    Line {
        ratio: finding.ratio,
        word: finding.word,
        said,
        proof: counted(finding, &proof(finding.ratio)),
        alone: None,
    }
}

/// Les effectifs d'abord : si la carte est étroite, c'est la fin de la
/// preuve qui s'abrège.
fn counted(finding: &Finding, rest: &str) -> String {
    format!("{} posts contre {} · {rest}", finding.with, finding.without)
}

/// « 8 fois sur 10, un post comme ça fait entre ×0,6 et ×2,4 de ton
/// ordinaire » : un effet moyen n'est pas une promesse.
fn alone(finding: &Finding) -> String {
    format!(
        "{OUT_OF_TEN} fois sur 10, un post comme ça fait entre {} et {} de ton ordinaire",
        times(finding.spread.low),
        times(finding.spread.high)
    )
}

const NONE_NOW: &str = "Rien qui tienne une fois les facteurs démêlés : il faut au moins 20 \
                        posts comparables, 5 de chaque côté d'un niveau, et un écart qui ne \
                        s'explique pas par les autres facteurs.";
const NONE_ADVICE: &str = "Aucune suggestion tant qu'aucun effet démêlé ne tient.";

/// Ce qui change maintenant et tient, puis les effets démêlés les plus
/// forts.
fn now(study: &Study, catalog: &Catalog) -> Vec<Line> {
    let mut shown: Vec<Line> = study
        .trends
        .iter()
        .filter(|trend| trend.holds())
        .filter_map(|trend| rising(catalog, trend))
        .take(SHOWN)
        .collect();
    // Un constat qui repose sur les mêmes posts qu'un autre déjà montré
    // (un hashtag toujours posé avec un autre) ne prend pas de place.
    let mut seen = Vec::new();
    let findings = study
        .model
        .effects
        .iter()
        .filter(|f| f.found.factor != Factor::Word)
        .filter(|f| {
            let key = (
                f.scope.clone(),
                f.with,
                f.without,
                (f.ratio.effect * 100.0).round(),
            );
            let fresh = !seen.contains(&key);
            seen.push(key);
            fresh
        });
    for finding in findings.take(SHOWN.saturating_sub(shown.len())) {
        let scope = named::scope(catalog, &finding.scope);
        let level = named::level(catalog, &finding.found);
        let mut line = line(
            finding,
            format!("{} : {level}", finding.found.factor.name()),
        );
        if !scope.is_empty() {
            line.proof = counted(finding, &format!("{scope} · {}", proof(finding.ratio)));
        }
        shown.push(line);
    }
    // Ce qui marche d'abord, ce qui baisse ensuite, chacun du plus fort au
    // plus faible.
    shown.sort_by_key(|line| line.ratio.effect < 1.0);
    shown
}

/// Un niveau en hausse ou en baisse ces deux dernières semaines.
fn rising(catalog: &Catalog, trend: &Trend) -> Option<Line> {
    let ratio = trend.ratio?;
    let way = if ratio.effect > 1.0 {
        "en hausse"
    } else {
        "en baisse"
    };
    Some(Line {
        ratio,
        word: trend.word,
        said: format!("{} {way}", named::level(catalog, &trend.found)),
        proof: format!(
            "{} posts contre {} · {} · 14 jours contre les 60 d'avant",
            trend.recent,
            trend.before,
            trend.found.factor.name()
        ),
        alone: None,
    })
}

/// « va avec ×1,8 tes vues habituelles, le reste égal ».
fn proof(ratio: Ratio) -> String {
    format!(
        "va avec {} tes vues habituelles, le reste égal",
        times(ratio.effect)
    )
}

fn lines(ui: &mut Ui, shown: &[Line], none: &str) {
    if shown.is_empty() {
        ui.label(RichText::new(none).color(style::MUTED));
        return;
    }
    for line in shown {
        let ink = if line.ratio.effect >= 1.0 { GOOD } else { BAD };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(times(line.ratio.effect))
                    .size(18.0)
                    .strong()
                    .color(ink),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(&line.said).strong().color(style::BRIGHT));
        });
        let small = |text: &str| RichText::new(text).size(style::DETAIL).color(style::MUTED);
        ui.horizontal(|ui| {
            strip(ui, &line.ratio, ink);
            if let Some(word) = line.word {
                ui.add_space(4.0);
                badge(ui, word, ink);
            }
            ui.add_space(6.0);
            // Trop longue pour la carte, la preuve s'abrège et se lit
            // entière au survol.
            ui.add(Label::new(small(&line.proof)).truncate());
        });
        if let Some(alone) = &line.alone {
            ui.label(small(alone));
        }
        ui.add_space(10.0);
    }
}

/// Les accroches des niches des comptes, puis du commun, qu'aucun post n'a
/// encore : des idées, pas des constats.
fn ideas(ui: &mut Ui, study: &Study, catalog: &Catalog, niches: &[String]) {
    let used: BTreeSet<&str> = study
        .samples
        .iter()
        .filter_map(|sample| sample.level(Factor::Hook))
        .collect();
    // Deux comptes de la même niche n'en doublent pas les idées.
    let niches: BTreeSet<&String> = niches.iter().collect();
    let own = niches
        .into_iter()
        .filter_map(|id| catalog.niche(Some(id.as_str())));
    let pool: Vec<&Entry> = own
        .flat_map(|niche| &niche.hooks)
        .chain(&catalog.hooks)
        .collect();
    let fresh: Vec<&&Entry> = pool
        .iter()
        .filter(|e| !used.contains(e.id.as_str()))
        .take(IDEAS)
        .collect();
    if fresh.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new("Idées du catalogue, jamais essayées dans tes posts").strong());
    for entry in fresh {
        ui.label(format!("{} — {}", entry.fr.name, entry.fr.definition));
        ui.label(
            RichText::new(format!("« {} »", entry.fr.example))
                .size(style::DETAIL)
                .color(style::MUTED),
        );
        ui.add_space(4.0);
    }
}
