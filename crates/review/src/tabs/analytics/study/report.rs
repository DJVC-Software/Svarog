//! Le « Rapport pour l'agent » (SV-437) : un Markdown compact, écrit dans
//! le dossier de l'analyse du cache, à donner à l'agent pour une lecture
//! plus fine à peu de tokens. Les constats retenus et ce qui change
//! maintenant, chiffres compris, avec leur mot et leurs intervalles
//! (SV-457), les pistes, puis les 20 meilleurs et les 20 pires posts par
//! performance relative, chacun avec sa fiche.

use std::fmt::Write as _;

use super::super::figures::{count, percent};
use super::named::{self, times};
use super::{early, gestures, model, opening, regime};
use crate::buffer::stamp;
use crate::insight::catalog::Catalog;
use crate::insight::engine::{Finding, OUT_OF_TEN, Sample, Study};
use crate::insight::{Archive, Video};
use crate::tabs::network;

/// Le nom du rapport, dans le dossier de l'analyse.
pub(super) const FILE: &str = "rapport-analyse.md";
/// Les meilleurs et les pires posts du rapport, de chaque côté.
const SIDE: usize = 20;
/// Les constats du rapport, au plus.
const FINDINGS: usize = 30;

/// Le rapport de `study`, sur les posts de `archive`.
pub(super) fn write(study: &Study, archive: &Archive, catalog: &Catalog) -> String {
    let mut text = String::new();
    let rated = study
        .samples
        .iter()
        .filter(|s| s.relative.is_some())
        .count();
    // Écrire dans une `String` n'échoue pas.
    let _ = writeln!(
        text,
        "# Analyse des posts\n\n{} posts, dont {rated} comparables à leur compte : ×1 = la \
         médiane des vues à J+7 des 20 posts précédents du compte ; un post de moins de 72 h \
         n'est pas comparé, un post de 3 à 7 jours l'est par ses vues prévues à J+7. Un écart \
         repose sur au moins 5 posts de chaque côté ; {} écarts testés, {} retenus par \
         Benjamini-Hochberg (q = 0,10) et d'au moins 15 %. Le mot dit P(effet du bon côté \
         de ×1) : probable ≥ 0,90, solide ≥ 0,975. « Démêlé » : l'effet propre d'un \
         facteur, toutes choses égales par ailleurs (modèle ridge, SV-458) ; les suggestions \
         en viennent. « Décrit » : un facteur à la fois, jamais plus que probable. Ce sont des \
         corrélations : « va avec », jamais « fait ». Les constats qui reposent sur les mêmes \
         posts sont réunis sur une ligne.\n",
        study.samples.len(),
        study.tested,
        study.retained,
    );
    model::write(&mut text, study, catalog);
    findings(&mut text, study, catalog);
    regime::report(&mut text, study, catalog);
    opening::report(&mut text, study, catalog);
    gestures::report(&mut text, study, catalog);
    early::report(&mut text, study);
    ranked(&mut text, study, archive);
    text
}

/// Les constats, ce qui change maintenant et les suggestions.
fn findings(text: &mut String, study: &Study, catalog: &Catalog) {
    let _ = writeln!(text, "\n## Décrit, facteur par facteur\n");
    if study.findings.is_empty() {
        let _ = writeln!(text, "Aucun : pas assez de données.");
    }
    for group in together(&study.findings).iter().take(FINDINGS) {
        let _ = writeln!(text, "- {}", line(catalog, group));
    }
    let _ = writeln!(
        text,
        "\n## Pistes décrites (ne passent pas le contrôle des fausses découvertes)\n"
    );
    if study.leads.is_empty() {
        let _ = writeln!(text, "Aucune.");
    }
    for group in together(&study.leads).iter().take(FINDINGS) {
        let _ = writeln!(text, "- {}", line(catalog, group));
    }
    let _ = writeln!(text, "\n## Maintenant (14 jours contre les 60 d'avant)\n");
    let holding: Vec<_> = study.trends.iter().filter(|trend| trend.holds()).collect();
    if holding.is_empty() {
        let _ = writeln!(text, "Rien qui tienne : pas assez de posts récents.");
    }
    for trend in holding {
        let _ = writeln!(text, "- {}", named::trend(catalog, trend));
    }
    let _ = writeln!(text, "\n## Suggestions\n");
    if study.advice.is_empty() {
        let _ = writeln!(text, "Aucune tant qu'aucun constat ne tient.");
    }
    for advice in &study.advice {
        let spread = advice.finding.spread;
        let _ = writeln!(
            text,
            "- {} ({OUT_OF_TEN} fois sur 10, un post comme ça fait entre {} et {} de l'ordinaire)",
            named::advice(catalog, advice),
            times(spread.low),
            times(spread.high),
        );
    }
}

/// Un groupe de constats, son mot et ses intervalles à 80 et 95 %.
pub(super) fn line(catalog: &Catalog, group: &[&Finding]) -> String {
    let Some(first) = group.first() else {
        return String::new();
    };
    let r = first.ratio;
    let word = first.word.map_or("", |word| word.name());
    format!(
        "{} — {word} (80 % : {} à {} ; 95 % : {} à {})",
        named::findings(catalog, group),
        times(r.low80),
        times(r.high80),
        times(r.low),
        times(r.high),
    )
}

/// Les constats réunis quand ils reposent sur les mêmes posts : même
/// découpage, mêmes effectifs, même effet. Un hashtag toujours posé avec
/// un mot ne fait qu'une ligne, et le rapport reste court.
pub(super) fn together(findings: &[Finding]) -> Vec<Vec<&Finding>> {
    let key = |f: &Finding| {
        (
            f.scope.clone(),
            f.with,
            f.without,
            (f.ratio.effect * 100.0).round(),
        )
    };
    let mut groups: Vec<Vec<&Finding>> = Vec::new();
    for finding in findings {
        let same = groups.iter_mut().find(|group| {
            group
                .first()
                .is_some_and(|first| key(first) == key(finding))
        });
        match same {
            Some(group) => group.push(finding),
            None => groups.push(vec![finding]),
        }
    }
    groups
}

/// Les meilleurs et les pires posts par performance relative.
fn ranked(text: &mut String, study: &Study, archive: &Archive) {
    let mut ranked: Vec<&Sample> = study
        .samples
        .iter()
        .filter(|s| s.relative.is_some())
        .collect();
    ranked.sort_by(|a, b| {
        b.relative
            .unwrap_or(0.0)
            .total_cmp(&a.relative.unwrap_or(0.0))
    });
    let _ = writeln!(text, "\n## Les {SIDE} meilleurs\n");
    for sample in ranked.iter().take(SIDE) {
        post(text, sample, archive);
    }
    let _ = writeln!(text, "\n## Les {SIDE} pires\n");
    for sample in ranked.iter().rev().take(SIDE) {
        post(text, sample, archive);
    }
}

/// Un post et sa fiche, en deux ou trois lignes.
fn post(text: &mut String, sample: &Sample, archive: &Archive) {
    let entry = archive.entries.iter().find(|entry| entry.key == sample.key);
    let body = entry.map_or("", |entry| entry.post.sheet.text.as_str());
    let body: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let body: String = body.chars().take(200).collect();
    let _ = writeln!(
        text,
        "- **{}** {} · {} · {} vues · {} · engagement {}\n  {body}",
        times(sample.relative.unwrap_or(0.0)),
        network::name(&sample.network),
        stamp(sample.at),
        count(sample.views),
        sample.key,
        percent(sample.engagement),
    );
    if let Some(video) = archive.video_of(&sample.key) {
        let _ = writeln!(text, "  Vidéo : {}", facts(video));
    }
}

/// Ce que la vidéo contient, sur une ligne.
pub(super) fn facts(video: &Video) -> String {
    let mut facts = vec![
        format!("{:.0} s", video.seconds),
        format!("{} plans", video.shots),
        format!("{:.0} coupes/min", video.cuts_per_minute),
        if video.subtitles {
            "sous-titres"
        } else {
            "sans sous-titres"
        }
        .to_owned(),
    ];
    if let Some(music) = &video.music {
        facts.push(format!("musique « {music} »"));
    }
    if !video.opening.is_empty() {
        facts.push(format!("ouverture « {} »", video.opening));
    }
    facts.join(" · ")
}
