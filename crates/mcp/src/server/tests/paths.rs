//! Tout champ de chemin publié passe par la garde des racines (SV-164), et
//! la règle qui le dit est elle-même éprouvée.
//!
//! Deux règles, parce qu'un oubli prend deux formes : un champ nommé
//! `path` ou `output`, et un champ dont la description porte la phrase que
//! le dépôt donne à un chemin, quel que soit son nom. La seconde n'était
//! gardée par rien — `schemars` replie les descriptions, et la phrase s'y
//! coupe — jusqu'à ce qu'elle ait son propre cas d'épreuve.

use super::*;

/// Les champs qu'un schéma publie et que la règle tient pour des chemins.
///
/// Deux règles, parce qu'un oubli prend deux formes : un champ *nommé*
/// `path` ou `output` — ce qu'un `path: String` neuf serait —, et un champ
/// dont la description porte la phrase que le dépôt donne à un chemin, quel
/// que soit son nom.
///
/// **La description est aplatie avant comparaison.** `schemars` publie la
/// doc rustdoc avec ses retours à la ligne, et la phrase s'y coupe :
/// mesuré, deux des quatre champs livrés la portaient coupée en deux.
/// Sans cet aplatissement, la seconde règle ne couvrait rien, et elle
/// serait tombée précisément sur le cas pour lequel elle est écrite — un
/// champ de chemin nommé autrement, dont la description se replie.
fn path_fields(schema: &Value) -> Vec<(String, Value)> {
    let mut fields = Vec::new();
    published_fields(schema, &mut fields);
    fields
        .into_iter()
        .filter(|(name, field)| {
            let description = field["description"].as_str().unwrap_or_default();
            name == "path" || name == "output" || flattened(description).contains(PATH_PHRASE)
        })
        .collect()
}

/// Le texte, tout blanc ramené à une espace unique.
fn flattened(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tout champ de chemin publié passe par la garde des racines (SV-164).
///
/// Le marqueur `format` ne vient que du type [`ToolPath`](crate::tools), et
/// ce type n'a pas d'autre sortie que `tools/paths::checked`.
#[tokio::test]
async fn every_published_path_parameter_is_bound_by_the_roots() -> TestResult {
    let workspace = Workspace::new()?;
    let tools = published_tools(testing::server(workspace.path())?).await?;
    let mut bound = 0;
    for tool in &tools {
        for (name, field) in path_fields(&tool["inputSchema"]) {
            assert_eq!(field["format"], json!(PATH_FORMAT), "{name} : {field}");
            bound += 1;
        }
    }
    // Une boucle qui n'a rien vu n'affirme rien : les quatre champs livrés
    // sont le plancher.
    assert!(bound >= PATH_FIELDS, "{bound} champ(s) de chemin publiés");
    Ok(())
}

/// La seconde règle éprouvée sur le cas pour lequel elle existe : un champ
/// de chemin **nommé autrement** que `path` ou `output`, dont la
/// description est repliée comme `schemars` la publie.
///
/// Sans elle, un tel champ publié en `String` nu traverserait le garde-fou
/// sans être vu. Le test tombe aussi si l'aplatissement disparaît : la
/// phrase est coupée en deux dans la description.
#[test]
fn a_path_field_named_otherwise_is_caught_by_its_description() {
    let replié = "Fichier où écrire la copie : absolu,\ndans la forme de\nl'OS du serveur, \
         sous une racine autorisée du serveur.";
    // L'oracle : la phrase ne se lit pas telle quelle dans la description
    // publiée, elle ne s'y lit qu'aplatie.
    assert!(!replié.contains(PATH_PHRASE));
    let schéma = json!({
        "type": "object",
        "properties": {
            "destination": { "type": "string", "description": replié },
            "clip_id": { "type": "string", "description": "L'identifiant du clip." },
        },
    });
    let caught: Vec<String> = path_fields(&schéma)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(caught, ["destination"]);
}
