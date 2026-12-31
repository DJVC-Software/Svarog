//! L'étiquetage par l'agent (SV-438) : la voie intelligente, sans moteur
//! d'IA dans Svarog. Diffusion écrit un lot compact en Markdown (les
//! identifiants permis, puis chaque post : texte, ouverture de la vidéo,
//! quelques faits) ; l'agent le lit et écrit un fichier d'étiquettes en
//! JSON, que Diffusion relit et valide contre le catalogue. Le format est
//! décrit dans `docs/analyse/etiquetage-agent.md`.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;

use serde::Deserialize;

use super::catalog::{Catalog, Entry};
use super::labels::{Axis, Tags};
use crate::buffer::stamp;

/// La version du fichier d'étiquettes que Diffusion lit.
pub(crate) const VERSION: u32 = 1;
/// Le texte d'un post gardé dans le lot, en caractères.
const TEXT_MAX: usize = 300;

/// Un post à étiqueter.
pub(crate) struct Item<'a> {
    pub key: &'a str,
    pub network: &'a str,
    pub niche: Option<&'a str>,
    pub at: i64,
    pub text: &'a str,
    /// Le texte des trois premières secondes de la vidéo, s'il est connu.
    pub opening: &'a str,
}

/// Ce que l'agent a rendu, validé : les étiquettes retenues par post, et
/// ce qui a été refusé, une phrase par refus.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Reply {
    pub tags: BTreeMap<String, Tags>,
    pub refused: Vec<String>,
}

#[derive(Deserialize)]
struct Written {
    version: u32,
    #[serde(default)]
    labels: Vec<BTreeMap<String, String>>,
}

/// Le lot des posts `items`, pour le fichier `reply` que l'agent écrira.
pub(crate) fn batch(catalog: &Catalog, items: &[Item<'_>], reply: &str) -> String {
    let mut text = String::new();
    // Écrire dans une `String` n'échoue pas.
    let _ = writeln!(
        text,
        "# Étiquettes à poser\n\nPour chaque post ci-dessous, choisis au plus un identifiant par axe \
         dans les listes permises, d'après le texte et l'ouverture. Laisse un axe absent plutôt que \
         de forcer. Écris le résultat dans `{reply}` :\n\n```json\n{{\"version\":{VERSION},\"labels\":\
         [{{\"post\":\"<clé>\",\"hook\":\"…\",\"format\":\"…\",\"tone\":\"…\",\"cta\":\"…\",\
         \"structure\":\"…\",\"topic\":\"…\"}}]}}\n```\n\n## Identifiants permis\n"
    );
    allowed(&mut text, catalog);
    let _ = writeln!(text, "\n## Posts ({})\n", items.len());
    for item in items {
        post(&mut text, item);
    }
    text
}

/// Les identifiants permis, axe par axe, avec leur nom.
fn allowed(text: &mut String, catalog: &Catalog) {
    let niche_hooks = catalog.niches.iter().flat_map(|niche| &niche.hooks);
    let hooks: Vec<&Entry> = catalog.hooks.iter().chain(niche_hooks).collect();
    let lists: [(Axis, Vec<&Entry>); 5] = [
        (Axis::Hook, hooks),
        (Axis::Format, catalog.formats.iter().collect()),
        (Axis::Tone, catalog.tones.iter().collect()),
        (Axis::Cta, catalog.ctas.iter().collect()),
        (Axis::Structure, catalog.structures.iter().collect()),
    ];
    for (axis, entries) in lists {
        let named: Vec<String> = entries
            .iter()
            .map(|entry| format!("{} ({})", entry.id, entry.fr.name))
            .collect();
        let _ = writeln!(text, "- **{}** : {}", axis.field(), named.join(", "));
    }
    for niche in &catalog.niches {
        let named: Vec<String> = niche
            .topics
            .iter()
            .map(|topic| format!("{} ({})", topic.id, topic.fr))
            .collect();
        let _ = writeln!(
            text,
            "- **topic**, niche {} : {}",
            niche.id,
            named.join(", ")
        );
    }
}

/// Un post du lot.
fn post(text: &mut String, item: &Item<'_>) {
    let niche = item.niche.unwrap_or("aucune");
    let _ = writeln!(
        text,
        "### {}\n{} · niche {niche} · {}",
        item.key,
        item.network,
        stamp(item.at)
    );
    let body: String = item.text.chars().take(TEXT_MAX).collect();
    let body = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let _ = writeln!(text, "Texte : {body}");
    if !item.opening.is_empty() {
        let _ = writeln!(text, "Ouverture : {}", item.opening);
    }
    text.push('\n');
}

/// Les étiquettes de `bytes`, le fichier rendu par l'agent, validées
/// contre `catalog` ; seules celles des posts `known` comptent.
///
/// # Errors
///
/// La raison, si le fichier n'est pas un fichier d'étiquettes de cette
/// version.
pub(crate) fn read(
    catalog: &Catalog,
    bytes: &[u8],
    known: &HashSet<&str>,
) -> Result<Reply, String> {
    let written: Written =
        serde_json::from_slice(bytes).map_err(|error| format!("fichier illisible : {error}"))?;
    if written.version != VERSION {
        return Err(format!(
            "version {} inconnue, {VERSION} attendue",
            written.version
        ));
    }
    let mut reply = Reply::default();
    for line in written.labels {
        let Some(key) = line.get("post").filter(|key| known.contains(key.as_str())) else {
            let key = line.get("post").map_or("(sans clé)", String::as_str);
            reply.refused.push(format!("{key} : post inconnu"));
            continue;
        };
        let mut tags = Tags::default();
        for axis in Axis::ALL {
            let Some(id) = line.get(axis.field()).filter(|id| !id.is_empty()) else {
                continue;
            };
            if known_id(catalog, axis, id) {
                tags.set(axis, Some(id.clone()));
            } else {
                reply
                    .refused
                    .push(format!("{key} : {} « {id} » inconnu", axis.field()));
            }
        }
        reply.tags.insert(key.clone(), tags);
    }
    Ok(reply)
}

/// Vrai si `id` est au catalogue sur `axis`.
fn known_id(catalog: &Catalog, axis: Axis, id: &str) -> bool {
    let has = |entries: &[Entry]| entries.iter().any(|entry| entry.id == id);
    let niches = catalog.niches.iter();
    match axis {
        Axis::Hook => has(&catalog.hooks) || niches.clone().any(|niche| has(&niche.hooks)),
        Axis::Format => has(&catalog.formats),
        Axis::Tone => has(&catalog.tones),
        Axis::Cta => has(&catalog.ctas),
        Axis::Structure => has(&catalog.structures),
        Axis::Topic => niches
            .flat_map(|niche| &niche.topics)
            .any(|topic| topic.id == id),
    }
}
