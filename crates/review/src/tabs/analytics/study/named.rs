//! Les constats de l'analyse dits en français (SV-437), pour l'écran
//! comme pour le rapport de l'agent : le nom d'un niveau tiré du
//! catalogue, l'effet en « × », la preuve, le découpage, la suggestion.

use super::super::figures::count;
use crate::insight::catalog::{Catalog, Entry};
use crate::insight::engine::clock::{BANDS, around};
use crate::insight::engine::{Advice, Factor, Finding, Move, Scope, Trait, Trend};
use crate::tabs::network;

/// Un rapport en « × », à une décimale : « ×1,8 » ; à deux près de ×1,
/// pour qu'une borne d'intervalle juste au-dessus ne se lise pas « ×1,0 ».
pub(super) fn times(value: f64) -> String {
    if (0.95..1.05).contains(&value) && (value - 1.0).abs() >= 0.005 {
        format!("×{value:.2}").replace('.', ",")
    } else {
        format!("×{value:.1}").replace('.', ",")
    }
}

/// Le nom d'un niveau : celui du catalogue pour une étiquette, le niveau
/// tel quel sinon.
pub(super) fn level(catalog: &Catalog, found: &Trait) -> String {
    let named = |entries: &[Entry]| {
        entries
            .iter()
            .find(|entry| entry.id == found.level)
            .map(|entry| entry.fr.name.clone())
    };
    let niche_hooks: Vec<Entry> = catalog
        .niches
        .iter()
        .flat_map(|n| n.hooks.clone())
        .collect();
    let name = match found.factor {
        Factor::Hook => named(&catalog.hooks).or_else(|| named(&niche_hooks)),
        Factor::Format => named(&catalog.formats),
        Factor::Tone => named(&catalog.tones),
        Factor::Cta => named(&catalog.ctas),
        Factor::Structure => named(&catalog.structures),
        Factor::Topic => catalog
            .niches
            .iter()
            .flat_map(|niche| &niche.topics)
            .find(|topic| topic.id == found.level)
            .map(|topic| topic.fr.clone()),
        _ => None,
    };
    name.unwrap_or_else(|| found.level.clone())
}

/// Le découpage : « sur `TikTok` · niche Cuisine », vide pour tout.
pub(super) fn scope(catalog: &Catalog, scope: &Scope) -> String {
    let mut parts = Vec::new();
    if let Some(network) = &scope.network {
        parts.push(format!("sur {}", network::name(network)));
    }
    if let Some(niche) = &scope.niche {
        let named = catalog
            .niche(Some(niche))
            .map_or(niche.as_str(), |n| n.fr.as_str());
        parts.push(format!("niche {named}"));
    }
    parts.join(" · ")
}

/// Des constats qui reposent sur les mêmes posts, sur une ligne :
/// « Hashtag : #fyp ; Mot du texte : astuce — va avec ×0,4 les vues
/// habituelles, 13 posts contre 28 · sur `LinkedIn` ».
pub(super) fn findings(catalog: &Catalog, group: &[&Finding]) -> String {
    let Some(first) = group.first() else {
        return String::new();
    };
    let names: Vec<String> = group
        .iter()
        .map(|finding| {
            format!(
                "{} : {}",
                finding.found.factor.name(),
                level(catalog, &finding.found)
            )
        })
        .collect();
    let mut said = format!(
        "{} — va avec {} les vues habituelles, {} posts contre {}",
        names.join(" ; "),
        times(first.ratio.effect),
        count(as_f64(first.with)),
        count(as_f64(first.without)),
    );
    let scope = scope(catalog, &first.scope);
    if !scope.is_empty() {
        said = format!("{said} · {scope}");
    }
    said
}

/// Un niveau dans le temps : « Format : Tuto — ×1,6 sur 14 jours (6
/// posts contre 9 avant) ».
pub(super) fn trend(catalog: &Catalog, trend: &Trend) -> String {
    let effect = trend
        .ratio
        .map_or_else(|| "—".to_owned(), |ratio| times(ratio.effect));
    format!(
        "{} : {} — {effect} sur 14 jours ({} posts contre {} avant)",
        trend.found.factor.name(),
        level(catalog, &trend.found),
        trend.recent,
        trend.before,
    )
}

/// Une suggestion : « Publie sur `TikTok` le mardi vers 19 h ».
pub(super) fn advice(catalog: &Catalog, advice: &Advice) -> String {
    let finding = &advice.finding;
    let on = finding
        .scope
        .network
        .as_ref()
        .map_or_else(String::new, |network| {
            format!(" sur {}", network::name(network))
        });
    let level = &finding.found.level;
    let named = self::level(catalog, &finding.found);
    match (advice.act, finding.found.factor) {
        (Move::When, Factor::Slot) => {
            let (day, band) = level.split_once(' ').unwrap_or((level, ""));
            format!("Publie{on} le {day} vers {} h", hour(band))
        }
        (Move::When, Factor::Weekday) => format!("Publie{on} le {level}"),
        (Move::When, _) => format!("Publie{on} vers {} h", hour(level)),
        (Move::More, Factor::Subtitles | Factor::Music) if level == "avec" => {
            format!("Garde {}{on}", the(finding.found.factor))
        }
        (Move::More, Factor::Subtitles | Factor::Music) => {
            format!(
                "Essaie sans {}{on}",
                finding.found.factor.name().to_lowercase()
            )
        }
        (Move::More, factor) => format!("Privilégie {} « {named} »{on}", the(factor)),
        (Move::Less, factor) => format!("Évite {} « {named} »{on}", the(factor)),
    }
}

/// Le facteur avec son article : « l'accroche », « le format ».
const fn the(factor: Factor) -> &'static str {
    match factor {
        Factor::Hook => "l'accroche",
        Factor::Format => "le format",
        Factor::Tone => "le ton",
        Factor::Cta => "l'appel à l'action",
        Factor::Structure => "la structure",
        Factor::Topic => "le sujet",
        Factor::Duration => "la durée",
        Factor::Cuts => "la cadence",
        Factor::Subtitles => "les sous-titres",
        Factor::Music => "la musique",
        Factor::Media => "le média",
        Factor::Length => "le texte",
        Factor::HashtagCount => "le nombre de hashtags",
        Factor::Hashtag => "le hashtag",
        Factor::Series => "la série",
        Factor::OpeningText => "le texte d'ouverture",
        Factor::OpeningVoice => "la parole d'ouverture",
        Factor::OpeningCut => "la coupe d'ouverture",
        Factor::Word => "le mot",
        Factor::Weekday | Factor::Hour | Factor::Slot => "le créneau",
        // Aucune suggestion n'en sort (`Factor::outcome`) ; le nom reste
        // juste si une phrase le reprend.
        Factor::WatchTime => "la durée vue",
        Factor::Retention => "le pourcentage vu",
        Factor::Chose => "le choix de regarder",
        Factor::Completion => "la vue en entier",
        Factor::Rewatch => "les revisionnages",
        Factor::Followers => "les abonnés gagnés",
        Factor::Source => "la source de trafic",
        Factor::RelativeRetention => "le pourcentage vu à durée égale",
        Factor::Held => "la part restée après l'accroche",
    }
}

/// L'heure ronde d'une tranche nommée : 19 pour « 18–21 h ».
fn hour(band: &str) -> usize {
    BANDS
        .iter()
        .position(|named| *named == band)
        .map_or(0, around)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "un nombre de posts tient dans un f64"
)]
const fn as_f64(value: usize) -> f64 {
    value as f64
}
