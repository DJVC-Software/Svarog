//! Ce que `initialize` dit du catalogue (SV-491) : la version du serveur et
//! les op de chaque outil, pour qu'un client sache qu'une op existe sans
//! relancer.
//!
//! **Pourquoi l'annoncer à `initialize`.** Un client comme Claude Code garde
//! les schémas des outils de sa première `tools/list` : une op ajoutée à un
//! outil existant reste invisible pour lui jusqu'à sa relance, alors que le
//! serveur la sert. La spécification MCP donne à `InitializeResult` deux
//! champs libres que le client lit à chaque connexion : `serverInfo.version`,
//! une chaîne, et `instructions`, un texte que le client peut montrer au
//! modèle. La liste des op va dans `instructions`, puisque c'est le modèle
//! qui choisit les op ; la version va dans les deux.
//!
//! **La version porte l'empreinte du catalogue.** Le paquet est versionné
//! `0.0.0` d'un commit à l'autre : la version seule ne dirait pas qu'un
//! outil a changé. On lui ajoute, en métadonnée de construction semver
//! (`0.0.0+<empreinte>`), les douze premiers chiffres du BLAKE3 des schémas
//! publiés : deux serveurs dont un outil diffère n'annoncent pas la même
//! version.
//!
//! **Tout se lit dans le routeur**, à chaque `get_info` : la liste ne peut
//! pas diverger de ce que `tools/list` publie, et une op ajoutée n'a rien
//! d'autre à déclarer. Une op est une valeur de la propriété `op` d'un
//! schéma de paramètres, sous les trois formes que `schemars` écrit :
//! `const` dans chaque variante, `enum`, ou `$ref` vers un `oneOf` de
//! `$defs` — sous un `anyOf` avec `null` quand l'op est facultative. Les `$defs` ne sont lus qu'à travers une `$ref` de `op` : les
//! op d'un lot (`batch`) sont celles de l'outil, déjà nommées.

use rmcp::model::{JsonObject, Tool};
use serde_json::Value;

/// Ce que le modèle lit à `initialize`, avant tout outil. En anglais : c'est
/// le modèle qui le lit, pas une personne.
const SUMMARY: &str = "Svarog is an agent-first video editing engine: \
    it exposes project, media, timeline, speech, preview and render operations \
    as tools, and the current project as a resource.";

/// Ce que le modèle doit faire d'une op qu'il lit ici sans la voir au
/// schéma.
const STALE: &str = "If a tool's schema lacks an op listed here, the client \
    cached an older tool list: restart the client after a Svarog update.";

/// La version annoncée et le texte des instructions, d'un même catalogue.
pub(super) struct Catalog {
    /// `serverInfo.version` : celle du paquet, avec l'empreinte des schémas.
    pub(super) version: String,
    /// `instructions` : le résumé, la version et les op de chaque outil.
    pub(super) instructions: String,
}

/// Ce que `initialize` annonce de `tools`.
pub(super) fn catalog(tools: &[Tool]) -> Catalog {
    let version = format!("{}+{}", env!("CARGO_PKG_VERSION"), fingerprint(tools));
    let listed: Vec<String> = tools
        .iter()
        .filter_map(|tool| {
            let ops = ops(&tool.input_schema);
            (!ops.is_empty()).then(|| format!("{} ({})", tool.name, ops.join(", ")))
        })
        .collect();
    let instructions = format!(
        "{SUMMARY} Server version {version}. Ops by tool: {}. {STALE}",
        listed.join("; ")
    );
    Catalog {
        version,
        instructions,
    }
}

/// Les douze premiers chiffres hexadécimaux du BLAKE3 des schémas publiés.
///
/// Une sérialisation qui échouerait laisse l'empreinte du vide : la version
/// reste annoncée, et `tools/list` échouerait de la même façon.
fn fingerprint(tools: &[Tool]) -> String {
    let bytes = serde_json::to_vec(tools).unwrap_or_default();
    let hash = blake3::hash(&bytes).to_hex();
    hash.as_str().chars().take(12).collect()
}

/// Les op que le schéma de paramètres `schema` admet, dans l'ordre du
/// schéma et sans doublon.
pub(super) fn ops(schema: &JsonObject) -> Vec<String> {
    let defs = schema.get("$defs").and_then(Value::as_object);
    let mut found = Vec::new();
    if let Some(op) = schema.get("properties").and_then(|props| props.get("op")) {
        named(op, defs, &mut found);
    }
    for (key, node) in schema {
        if key != "$defs" {
            collect(node, defs, &mut found);
        }
    }
    found
}

/// Les op des propriétés `op` que `node` et ses enfants déclarent.
fn collect(node: &Value, defs: Option<&JsonObject>, found: &mut Vec<String>) {
    match node {
        Value::Object(map) => {
            if let Some(op) = map.get("properties").and_then(|props| props.get("op")) {
                named(op, defs, found);
            }
            for child in map.values() {
                collect(child, defs, found);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect(child, defs, found);
            }
        }
        _ => {}
    }
}

/// Les valeurs que le schéma d'une propriété `op` admet.
fn named(op: &Value, defs: Option<&JsonObject>, found: &mut Vec<String>) {
    let enumerated = op
        .get("enum")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let constant = op.get("const").into_iter();
    for value in constant.chain(enumerated).filter_map(Value::as_str) {
        if !found.iter().any(|known| known == value) {
            found.push(value.to_owned());
        }
    }
    let target = op
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|reference| reference.strip_prefix("#/$defs/"))
        .and_then(|name| defs?.get(name));
    if let Some(def) = target {
        named(def, defs, found);
    }
    let variants = ["oneOf", "anyOf"]
        .into_iter()
        .filter_map(|key| op.get(key).and_then(Value::as_array))
        .flatten();
    for variant in variants {
        named(variant, defs, found);
    }
}
