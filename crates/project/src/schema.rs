//! Le schéma JSON publié du fichier `.svarog` (SV-118, ADR 0015).
//!
//! Dérivé des types qui écrivent le fichier, jamais redit à la main : c'est
//! ce que l'ADR 0007 a déjà tranché pour les outils MCP, et ce qui fait que
//! le schéma ne peut pas prendre du retard sur la forme écrite. `schemars`
//! honore `try_from`/`into`, donc un [`Timecode`](svarog_timeline::Timecode)
//! sort en `{"type": "string"}` avec son motif, et non en `{num, den}`.
//!
//! Trois choses s'ajoutent à ce que le derive donne, chacune parce que le
//! derive seul mentirait :
//!
//! - `schema_version` en `const` et non en entier quelconque — un fichier
//!   d'une autre version est migré ou refusé avant d'être typé
//!   (`format::check_schema`), donc ce logiciel n'en écrit qu'une ;
//! - les tableaux `required` triés : ils décrivent un ensemble, et sans tri
//!   déplacer un champ dans une structure Rust changerait le fichier publié
//!   sans rien changer au contrat — une épreuve qui tombe pour rien finit
//!   désactivée ;
//! - les `description` débarrassées de ce qui n'est que du Rust : les blocs
//!   de code et les liens intra-doc. Mesuré sur le schéma dérivé nu : 156
//!   descriptions, 29 442 octets, dont 12 blocs de code pesant 13 227 des
//!   55 119 octets du fichier — les 12 sont des doctests, chacun avec ses
//!   lignes cachées `# ` et ses `use svarog_timeline::…`. Un outil tiers n'en
//!   fait rien. La prose reste entière, elle : c'est elle qui dit ce que le
//!   schéma ne sait pas exprimer, « la durée est strictement positive ».
//!
//! L'écriture passe par [`crate::format::write`], l'écriture canonique du
//! fichier de projet : le schéma est donc trié à tous les niveaux par la
//! même fonction que le projet lui-même, et non par l'ordre où `schemars`
//! a rempli une `Map`.

use std::borrow::Cow;

use schemars::generate::SchemaSettings;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde_json::Value;

use crate::domain::{CURRENT_SCHEMA, Project};
use crate::error::Error;

#[cfg(test)]
mod tests;

/// Le schéma JSON (draft 2020-12) du fichier `.svarog`, en JSON canonique.
///
/// C'est le texte que `docs/schema/svarog-v{N}.json` porte, `N` valant
/// [`CURRENT_SCHEMA`](crate::CURRENT_SCHEMA) ; `svarog schema` (SV-173) ne
/// fait que l'écrire là. Deux appels dans deux processus donnent le même
/// texte à l'octet.
///
/// # Errors
///
/// [`Error::Json`] si le schéma ne s'écrit pas en JSON ; aucun schéma
/// dérivé ici n'est dans ce cas.
pub fn schema_json() -> Result<String, Error> {
    let mut generator: SchemaGenerator = SchemaSettings::draft2020_12().into_generator();
    let schema = generator.root_schema_for::<Project>();
    let mut value = serde_json::to_value(&schema).map_err(|source| Error::Json { source })?;
    published(&mut value);
    crate::format::write(&value)
}

/// Ce qui sépare le schéma dérivé du schéma publié : l'ordre de `required`, et
/// ce que les `description` portent de Rust.
fn published(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            if let Some(Value::Array(names)) = fields.get_mut("required") {
                names.sort_by(|left, right| left.as_str().cmp(&right.as_str()));
            }
            if let Some(Value::String(text)) = fields.get_mut("description") {
                *text = for_a_reader_of_json(text);
            }
            for child in fields.values_mut() {
                published(child);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(published),
        _ => {}
    }
}

/// Une description de rustdoc, ramenée à ce qu'un lecteur de JSON peut lire.
///
/// Les blocs de code partent, puis les liens intra-doc, puis le préfixe
/// `crate::` qu'un lien raccourci laisse derrière lui — trois formes qui ne
/// parlent qu'à qui compile ce dépôt.
fn for_a_reader_of_json(text: &str) -> String {
    let prose = without_code_blocks(text);
    without_rustdoc_links(&prose).replace("`crate::", "`")
}

/// Ce qui reste d'une description sans ses blocs de code.
///
/// Mesuré : les 12 blocs du schéma sont des doctests Rust, chacun avec ses
/// lignes cachées `# `. Une clôture manquante ferait disparaître la fin de la
/// description ; rustdoc les exige appariées, et `cargo doc` est une barrière.
fn without_code_blocks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            inside = !inside;
            continue;
        }
        if inside {
            continue;
        }
        // Le bloc retiré laisse deux lignes vides bout à bout : une seule
        // sépare deux paragraphes en markdown.
        if line.is_empty() && out.ends_with("\n\n") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim_end().to_owned()
}

/// Un lien intra-doc perd sa cible et garde son texte.
///
/// Les deux formes que rustdoc admet : celle qui nomme sa cible entre
/// parenthèses, et le lien raccourci qui n'en nomme pas. Seule la cible part —
/// le texte du lien est de la prose, et c'est lui qui documente. Un lien vers
/// le web est laissé : il est lisible par qui lit le schéma.
fn without_rustdoc_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some((label, tail)) = link_at(after) {
            out.push_str(label);
            rest = tail;
        } else {
            // Pas un lien : le crochet est de la prose et se recopie.
            out.push('[');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Ce qui suit un `[` : le texte du lien et la suite, quand c'en est un.
///
/// Un lien intra-doc tient sur une ligne et son texte ne porte pas de `[`.
/// Sans cette borne, un `]` bien plus loin ferait passer de la prose — un
/// intervalle `[start, end)`, mesuré dans deux descriptions — pour un lien, et
/// mangerait tout ce qui les sépare.
fn link_at(after: &str) -> Option<(&str, &str)> {
    let close = after.find(']')?;
    let label = &after[..close];
    if label.contains('[') || label.contains('\n') {
        return None;
    }
    let rest = &after[close + 1..];
    if let Some(tail) = after_rust_target(rest) {
        return Some((label, tail));
    }
    // Lien raccourci, `[`Markers::insert`]` : rustdoc n'en fait un que sur un
    // chemin, et le dépôt les écrit entre accents graves.
    let backticked = label.len() > 1 && label.starts_with('`') && label.ends_with('`');
    backticked.then_some((label, rest))
}

/// La suite, quand la cible entre parenthèses est un chemin Rust.
///
/// Une URL reste : elle est lisible par qui lit le schéma. Un blanc trahit de
/// la prose entre parenthèses plutôt qu'une cible.
fn after_rust_target(rest: &str) -> Option<&str> {
    let inner = rest.strip_prefix('(')?;
    let end = inner.find(')')?;
    let target = &inner[..end];
    let is_rust_path =
        !target.contains(char::is_whitespace) && !target.contains("://") && !target.contains('/');
    is_rust_path.then_some(&inner[end + 1..])
}

/// La version du schéma, publiée en `const`.
///
/// Un fichier d'un schéma passé est migré avant d'arriver au typage, un plus
/// récent est refusé par `format::check_schema` avant que rien ne soit typé.
/// La publier en `{"type": "integer"}` annoncerait donc des fichiers que le
/// lecteur refuse.
pub(crate) struct SchemaVersion;

impl JsonSchema for SchemaVersion {
    fn schema_name() -> Cow<'static, str> {
        "SchemaVersion".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "const": CURRENT_SCHEMA })
    }
}
