//! Le curseur d'une page : un rang dans la suite, et l'empreinte de la
//! suite qui l'a produit (ADR 0007).
//!
//! Un décalage nu se décale — une insertion entre deux pages ferait sauter
//! ou répéter un élément sans que rien ne le dise. Le curseur porte donc
//! l'empreinte de ce que la page précédente a vu : l'état changé, elle ne
//! correspond plus, et l'appel est refusé par `invalid_cursor` au lieu de
//! rendre une page fausse. L'empreinte tient à ce qui nomme et ordonne
//! chaque élément — sa piste, son identifiant, son instant —, non à son
//! contenu : renommer un marqueur ne périme pas la page d'après, le
//! déplacer si.
//!
//! Une exception, le groupe de liens d'un clip (SV-268) : un lien relie
//! deux entrées que deux pages peuvent séparer, là où un nom n'appartient
//! qu'à la sienne. Non haché, un lien posé entre deux pages rendrait un
//! membre nul sur la première et l'autre dans le groupe sur la seconde :
//! un groupe d'un seul membre, que le domaine n'admet pas, et un glissé
//! qui en déplacerait deux. Haché, il périme le curseur, et le client
//! relit depuis la première page. Le reste de ce que SV-268 a ajouté est
//! du contenu : la cadence et la résolution, fixées à la création ;
//! `muted` et `locked`, au résumé, que chaque page redonne ; `enabled` et
//! `speed`, que chaque entrée porte seule.
//!
//! Le rang d'historique (SV-269) n'est pas haché non plus, bien qu'il
//! change à presque chaque écriture, et ce n'est pas faute d'y rien
//! gagner. Une écriture qui ne déplace aucune entrée, une borne de sortie
//! rognée sans ripple ou un `slip`, laisse juste la page d'après mais peut
//! changer une entrée d'une page déjà lue : la lecture assemblée mêle alors
//! deux états, ce que le rang haché aurait refusé, comme toute écriture
//! qui le fait bouger. Il ne l'est pas parce que l'empreinte ne garde que
//! l'ordre de la suite — sans quoi une page saute ou répète un élément —,
//! jamais le contenu des entrées : le hacher ferait d'un curseur de
//! pagination un garde d'instantané. Ce garde coûterait : chaque écriture
//! d'une session du serveur partagé (ADR 0016) périmerait toute lecture en
//! plusieurs pages en cours dans les autres, et la fenêtre, qui ne reprend
//! que deux fois (`crates/review`, `client/read.rs`), pourrait échouer sous
//! une suite de rognages qu'elle traverse aujourd'hui. Et il resterait
//! troué : le rang ne bouge plus au palier de la profondeur, et revient au
//! même après un retour suivi d'une écriture de même nature (`rank.rs`).
//! Le résumé redonne le rang à chaque page : un client qui veut un seul
//! état compare celui de chaque page à celui de la première, voit ce que le
//! hachage aurait vu, aux mêmes trous près, et choisit de relire. Aucun
//! client du dépôt ne le fait encore : la fenêtre ne lit pas le rang.
//!
//! La chaîne est opaque : l'agent la recopie de `next_cursor` sans la lire.
//! Elle n'a de sens que pour le serveur qui l'a écrite.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde_json::json;
use svarog_timeline::{LinkGroup, Timeline};

use crate::error::adapter::INVALID_CURSOR;
use crate::error::{ToolError, tool_error};

use super::entries::Entry;

/// L'empreinte de la suite filtrée de `timeline` : ce qui distingue l'état
/// qu'une page a vu de celui que la suivante retrouve.
pub(super) fn fingerprint(timeline: &Timeline, entries: &[Entry<'_>]) -> u64 {
    let mut hasher = DefaultHasher::new();
    entries.len().hash(&mut hasher);
    for entry in entries {
        identity(timeline, entry, &mut hasher);
    }
    hasher.finish()
}

/// Le curseur de la page qui commence au rang `offset`.
pub(super) fn encode(fingerprint: u64, offset: usize) -> String {
    format!("{fingerprint:016x}.{offset}")
}

/// Le rang où reprendre.
///
/// # Errors
///
/// `invalid_cursor` si `cursor` n'a pas la forme d'un curseur, s'il vient
/// d'un autre état que celui-ci, ou s'il désigne un rang qu'aucune page
/// n'a pu rendre : `next_cursor` ne nomme jamais ni le premier élément ni
/// au-delà du dernier.
pub(super) fn decode(cursor: &str, fingerprint: u64, len: usize) -> Result<usize, ToolError> {
    let refused = || {
        tool_error(INVALID_CURSOR, "curseur inconnu de cet état de la timeline")
            .with_details(json!({ "parameter": "cursor" }))
    };
    let (seen, rank) = cursor.split_once('.').ok_or_else(refused)?;
    let offset: usize = rank.parse().map_err(|_| refused())?;
    let issued = seen == format!("{fingerprint:016x}") && 0 < offset && offset < len;
    issued.then_some(offset).ok_or_else(refused)
}

/// Ce qui nomme un élément et le place dans la suite, et le groupe de liens
/// d'un clip ; son contenu n'en est pas.
fn identity(timeline: &Timeline, entry: &Entry<'_>, hasher: &mut DefaultHasher) {
    match entry {
        Entry::Clip(track, clip) => {
            let group = timeline.link_of(clip.id).map(LinkGroup::id);
            (0_u8, track, clip.id, clip.position, group).hash(hasher);
        }
        Entry::Layer(track, layer) => (1_u8, track, layer.id, layer.range).hash(hasher),
        Entry::Transition(track, at, _) => (2_u8, track, at).hash(hasher),
        Entry::Marker(marker) => (3_u8, marker.id, marker.at).hash(hasher),
    }
}
