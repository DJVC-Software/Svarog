//! « L'accroche et la rétention » (SV-460) : réseau par réseau, quelle
//! mesure l'analyse lit pour le pourcentage vu à durée égale et pour la
//! part restée après l'accroche, et quand elle manque ; puis les
//! accroches et ouvertures qui vont avec plus, ou moins, de spectateurs
//! restés. Aucun seuil : les réseaux n'en publient pas, tout se lit face
//! à l'ordinaire du compte.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use egui::{Label, RichText, Ui};

use super::super::figures::count;
use super::super::view::{BAD, GOOD};
use super::interval::{badge, strip};
use super::named::{self, times};
use crate::insight::catalog::Catalog;
use crate::insight::engine::retention::{Basis, CURVE};
use crate::insight::engine::{Finding, Sample, Study};
use crate::insight::watch::{Signal, hook_measure, offered};
use crate::tabs::network;
use crate::window::style;

/// Le titre de la carte.
pub(super) const TITLE: &str = "L'accroche et la rétention";
/// Les écarts montrés, au plus ; le rapport les donne tous.
const SHOWN: usize = 4;

/// Ce que les posts d'un réseau ont de mesures.
#[derive(Default)]
struct Coverage {
    percent: usize,
    curve: usize,
    band: usize,
    hooked: usize,
}

fn coverage(samples: &[Sample], network: &str) -> Coverage {
    let mut seen = Coverage::default();
    for sample in samples.iter().filter(|s| s.network == network) {
        seen.percent += usize::from(sample.seen.percent.is_some());
        seen.curve += usize::from(sample.seen.basis == Some(Basis::Curve));
        seen.band += usize::from(sample.seen.basis == Some(Basis::Band));
        seen.hooked += usize::from(sample.seen.held.is_some());
    }
    seen
}

/// Ce que l'analyse lit du pourcentage vu d'un réseau, ou pourquoi elle
/// n'en lit pas.
fn watched(network: &str, seen: &Coverage) -> String {
    let name = network::name(network);
    if seen.curve + seen.band > 0 {
        let mut said = String::from("% vu à durée égale :");
        if seen.curve > 0 {
            let _ = write!(
                said,
                " {} posts face à la courbe durée → % vu du compte",
                seen.curve
            );
        }
        if seen.band > 0 {
            let _ = write!(
                said,
                " {} posts face à la médiane de leur tranche de durée (courbe dès {CURVE} posts)",
                seen.band
            );
        }
        return said;
    }
    if seen.percent > 0 {
        return format!(
            "% vu à durée égale : manque, {} posts ont un % vu, moins de trois par tranche de durée",
            seen.percent
        );
    }
    if offered(network).contains(&Signal::Percent) {
        format!("% vu à durée égale : manque, importe un export de {name}")
    } else {
        format!(
            "% vu à durée égale : manque, {name} n'exporte pas de % moyen vu (déduit pour les \
             vidéos publiées depuis Svarog)"
        )
    }
}

/// La mesure de l'accroche d'un réseau, ou pourquoi elle manque.
fn hooked(network: &str, seen: &Coverage) -> String {
    match hook_measure(network) {
        Some(measure) if seen.hooked > 0 => format!(
            "après l'accroche : {} · {} posts",
            measure.name(),
            seen.hooked
        ),
        Some(measure) => format!(
            "après l'accroche : manque, aucun post n'a encore {} (au moins 4 par compte)",
            measure.name()
        ),
        None if seen.hooked > 0 => {
            format!("après l'accroche : rétention à 3 s · {} posts", seen.hooked)
        }
        None => "après l'accroche : manque, ses exports connus ne la donnent pas".to_owned(),
    }
}

/// « Accroche : Question — va avec ×1,3 de spectateurs restés après
/// l'accroche, 30 posts contre 30 · sur Instagram ».
fn sentence(catalog: &Catalog, finding: &Finding) -> String {
    let mut said = format!(
        "{} : {} — va avec {} de spectateurs restés après l'accroche, {} posts contre {}",
        finding.found.factor.name(),
        named::level(catalog, &finding.found),
        times(finding.ratio.effect),
        count(as_f64(finding.with)),
        count(as_f64(finding.without)),
    );
    let scope = named::scope(catalog, &finding.scope);
    if !scope.is_empty() {
        let _ = write!(said, " · {scope}");
    }
    said
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(style::DETAIL).color(style::MUTED)
}

/// La carte.
pub(super) fn card(ui: &mut Ui, study: &Study, catalog: &Catalog) {
    let networks: BTreeSet<&str> = study.samples.iter().map(|s| s.network.as_str()).collect();
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, TITLE);
        let said = "Une vidéo courte est mécaniquement vue plus loin : le % vu se compare à \
                    celui de tes posts de durée comparable, la part restée après l'accroche à \
                    l'ordinaire du compte. Aucun seuil officiel : les réseaux n'en publient pas.";
        ui.label(small(said));
        ui.add_space(6.0);
        for network in networks {
            let seen = coverage(&study.samples, network);
            ui.horizontal(|ui| {
                network::badge(ui, network);
                if offered(network).is_empty() {
                    let none = format!(
                        "{} ne donne pas d'export que Svarog lise",
                        network::name(network)
                    );
                    ui.add(Label::new(small(&none)).truncate());
                } else {
                    let line = format!("{} · {}", watched(network, &seen), hooked(network, &seen));
                    ui.add(Label::new(small(&line)).truncate());
                }
            });
        }
        ui.add_space(8.0);
        findings(ui, study, catalog);
    });
    ui.add_space(16.0);
}

/// Les écarts retenus, ou combien ont été testés.
fn findings(ui: &mut Ui, study: &Study, catalog: &Catalog) {
    let hooks = &study.hooks;
    if hooks.kept.is_empty() {
        let said = if hooks.tested == 0 {
            "Aucun écart à tester : il faut 5 posts de chaque côté qui ont la part restée."
                .to_owned()
        } else {
            format!(
                "{} écarts testés sur l'accroche et l'ouverture, aucun retenu.",
                hooks.tested
            )
        };
        ui.label(RichText::new(said).color(style::MUTED));
        return;
    }
    for finding in hooks.kept.iter().take(SHOWN) {
        let ink = if finding.ratio.effect >= 1.0 {
            GOOD
        } else {
            BAD
        };
        ui.horizontal(|ui| {
            strip(ui, &finding.ratio, ink);
            if let Some(word) = finding.word {
                ui.add_space(4.0);
                badge(ui, word, ink);
            }
            ui.add_space(6.0);
            let line = RichText::new(sentence(catalog, finding)).color(style::BRIGHT);
            ui.add(Label::new(line).truncate());
        });
    }
    let said = format!(
        "{} écarts testés, {} retenus · va avec ne veut pas dire cause",
        hooks.tested,
        hooks.kept.len()
    );
    ui.label(small(&said));
}

/// La carte, pour le rapport de l'agent : les mesures par réseau, les
/// écarts retenus et les pistes.
pub(super) fn report(text: &mut String, study: &Study, catalog: &Catalog) {
    let networks: BTreeSet<&str> = study.samples.iter().map(|s| s.network.as_str()).collect();
    // Écrire dans une `String` n'échoue pas.
    let _ = writeln!(text, "## {TITLE}\n");
    for network in networks.into_iter().filter(|n| !offered(n).is_empty()) {
        let seen = coverage(&study.samples, network);
        let _ = writeln!(
            text,
            "- {} : {} ; {}.",
            network::name(network),
            watched(network, &seen),
            hooked(network, &seen)
        );
    }
    let hooks = &study.hooks;
    for (finding, kind) in hooks
        .kept
        .iter()
        .map(|f| (f, "retenu"))
        .chain(hooks.leads.iter().map(|f| (f, "piste")))
    {
        let word = finding.word.map_or("", |word| word.name());
        let _ = writeln!(
            text,
            "- {kind} ({word}, {} à {} à 95 %) : {}.",
            times(finding.ratio.low),
            times(finding.ratio.high),
            sentence(catalog, finding)
        );
    }
    let _ = writeln!(text, "- {} écarts testés.\n", hooks.tested);
}

#[expect(
    clippy::cast_precision_loss,
    reason = "un nombre de posts tient dans un f64"
)]
const fn as_f64(value: usize) -> f64 {
    value as f64
}
