//! Ce que le serveur annonce et ce qu'il publie, et l'outil d'épreuve sur
//! lequel les refus de schéma se mesurent ([`calls`]).
//!
//! Le catalogue publié est celui de production, sous instantané. Ce qui se
//! joue sur un paramètre qu'aucun outil publié ne porte — une
//! énumération — passe par un outil d'épreuve monté pour l'occasion sur un
//! routeur à lui, sur une session réelle.

use std::error::Error as StdError;

use rmcp::handler::server::tool::schema_for_input;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::Tool;
use rmcp::{ServerHandler, schemars};
use serde::Deserialize;
use serde_json::{Value, json};

use super::*;
use crate::error::{ToolError, tool_error};
use crate::schema::undescribed_fields;
use crate::testing::{self, Session, TestResult, Workspace};

mod budget;
mod calls;
// Ce que `initialize` dit du catalogue (SV-491).
mod catalog;
// Le réveil des abonnés, fait hors du verrou du projet (SV-276).
mod held;
mod paths;
mod stuck;
// Les outils qui paniquent et ce que la garde de `call_tool` en fait
// (SV-219).
mod unwind;

/// L'outil d'épreuve ne prend pas le nom d'un outil à venir, qu'il
/// masquerait le jour où celui-ci arrive : `probe` n'est pas un domaine de
/// la liste fermée de l'ADR 0007, et c'est voulu.
const PROBE: &str = "probe_edit";

/// Le marqueur qu'un champ de chemin publie (`tools/paths.rs`). Écrit ici et
/// non importé : asserter contre la constante que le code lit laisserait
/// passer un marqueur renommé des deux côtés à la fois.
const PATH_FORMAT: &str = "svarog-path";

/// La phrase par laquelle tout champ de chemin du dépôt se décrit.
const PATH_PHRASE: &str = "dans la forme de l'OS du serveur";

/// Combien de champs de chemin sont livrés : `project_new.path`,
/// `project_open.path`, `media_import.path`, `render_start.output`,
/// `subtitles_set.path`.
const PATH_FIELDS: usize = 5;

/// Les paramètres d'épreuve, dans la forme que l'ADR 0007 impose aux
/// paramètres de tout outil : `snake_case`, `deny_unknown_fields`, une
/// énumération en chaîne, une description par champ.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProbeParams {
    /// L'identifiant du clip, forme décimale de son `u64`.
    clip_id: String,
    /// L'opération demandée ; lecture seule par défaut.
    #[serde(default)]
    op: Option<ProbeOp>,
    /// Le nombre d'éléments par page ; toute la page par défaut.
    #[serde(default)]
    limit: Option<u32>,
}

/// Une énumération de paramètre dans la forme de l'ADR 0007 : une chaîne
/// `snake_case`, jamais un entier.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ProbeOp {
    /// Lire sans écrire.
    Inspect,
    /// Supprimer en refermant le trou.
    RippleDelete,
}

/// L'outil d'épreuve ne tourne que si le schéma a laissé passer les
/// paramètres ; sur `clip_id` inconnu il refuse par son propre code, ce qui
/// distingue un refus d'outil d'un refus de schéma.
fn probe_edit(Parameters(params): Parameters<ProbeParams>) -> Result<String, ToolError> {
    if params.clip_id == "0" {
        return Err(tool_error("unknown_clip", "clip ClipId(0) inconnu"));
    }
    Ok(format!(
        "{} {:?} {:?}",
        params.clip_id, params.op, params.limit
    ))
}

/// Un serveur dont le routeur ne porte que l'outil d'épreuve. Le service
/// est celui de production : aucun de ces tests ne l'appelle, mais le
/// serveur n'existe pas sans lui.
fn probe_server(workspace: &Workspace) -> Result<SvarogServer, Box<dyn StdError>> {
    let schema = schema_for_input::<ProbeParams>()?;
    let tool = Tool::new(PROBE, "Outil d'épreuve du schéma.", schema);
    let mut server = testing::server(workspace.path())?;
    server.tool_router = ToolRouter::new().with_route((tool, probe_edit));
    Ok(server)
}

/// Les champs sans description d'un outil publié : ceux de son schéma
/// d'entrée et ceux de son schéma de réponse. L'ADR 0007 les range dans la
/// même phrase (« Paramètres et réponses ») ; le jour où un outil déclare un
/// `outputSchema`, il est tenu comme l'entrée.
fn undescribed_published_fields(tool: &Value) -> Result<Vec<String>, Box<dyn StdError>> {
    let Some(input) = tool["inputSchema"].as_object() else {
        return Err(format!("schéma d'entrée absent : {tool}").into());
    };
    let mut missing = undescribed_fields(input);
    if let Some(output) = tool.get("outputSchema").and_then(Value::as_object) {
        missing.extend(undescribed_fields(output));
    }
    Ok(missing)
}

/// Tous les champs d'un schéma publié, par leur nom, `$defs` compris.
fn published_fields(schema: &Value, fields: &mut Vec<(String, Value)>) {
    match schema {
        Value::Object(map) => {
            if let Some(Value::Object(properties)) = map.get("properties") {
                for (name, field) in properties {
                    fields.push((name.clone(), field.clone()));
                }
            }
            for nested in map.values() {
                published_fields(nested, fields);
            }
        }
        Value::Array(items) => {
            for item in items {
                published_fields(item, fields);
            }
        }
        _ => {}
    }
}

/// La liste d'outils que le serveur publie, telle que l'agent la lit, la
/// session refermée derrière.
async fn published_tools(server: SvarogServer) -> Result<Vec<Value>, Box<dyn StdError>> {
    let mut session = Session::serve(server);
    let tools = session.tools().await?;
    session.end().await?;
    Ok(tools)
}

#[test]
fn the_server_announces_itself_as_svarog() -> TestResult {
    let workspace = Workspace::new()?;
    let info = testing::server(workspace.path())?.get_info();
    assert_eq!(info.server_info.name, "svarog");
    assert!(!info.server_info.version.is_empty());
    Ok(())
}

#[test]
fn tools_are_enabled_without_a_list_changed_notification() -> TestResult {
    let workspace = Workspace::new()?;
    let info = testing::server(workspace.path())?.get_info();
    let tools = info.capabilities.tools.as_ref();
    assert!(tools.is_some());
    assert_eq!(tools.and_then(|tools| tools.list_changed), None);
    Ok(())
}

#[test]
fn instructions_are_present_and_short() -> TestResult {
    let workspace = Workspace::new()?;
    let info = testing::server(workspace.path())?.get_info();
    let instructions = info.instructions.unwrap_or_default();
    assert!(!instructions.is_empty());
    // Le résumé et la liste des op (SV-491) tiennent dans 2 048 octets :
    // un client peut tronquer des instructions plus longues, et l'op
    // perdue serait celle de la fin.
    assert!(instructions.len() < 2_048, "{}", instructions.len());
    Ok(())
}

/// Le contrat des outils est leur schéma dans `tools/list` (ADR 0007,
/// « Versionnage ») : il change par une relecture de ce fichier, jamais en
/// silence.
#[tokio::test]
async fn the_published_tool_list_is_the_contract_under_snapshot() -> TestResult {
    let workspace = Workspace::new()?;
    let tools = published_tools(testing::server(workspace.path())?).await?;
    insta::assert_snapshot!("tools_list", serde_json::to_string_pretty(&tools)?);
    Ok(())
}

/// Ce que `schemars` écrit d'une énumération — une chaîne `snake_case` par
/// membre, jamais un entier — reste sous instantané ici, sur un outil
/// d'épreuve qui ne bouge pas. La production en publie depuis SV-144
/// (`timeline_edit` : `op`, `edge`, `mode`, `kind`), et son propre
/// instantané les tient ; celui-ci garde la forme, indépendamment des
/// outils du jour.
#[tokio::test]
async fn an_enumeration_parameter_is_published_as_snake_case_strings() -> TestResult {
    let workspace = Workspace::new()?;
    let tools = published_tools(probe_server(&workspace)?).await?;
    insta::assert_snapshot!("probe_tools_list", serde_json::to_string_pretty(&tools)?);
    Ok(())
}

/// Un champ sans description coûte à l'agent une lecture qu'il ne peut pas
/// faire : le nom seul ne dit ni la forme d'une fraction, ni celle d'un
/// chemin, ni la valeur par défaut d'un paramètre facultatif.
#[tokio::test]
async fn every_published_parameter_carries_a_description() -> TestResult {
    let workspace = Workspace::new()?;
    let tools = published_tools(testing::server(workspace.path())?).await?;
    // Une boucle sur une liste vide n'affirme rien : l'audit ne mord que
    // parce que des outils sont publiés.
    assert!(!tools.is_empty());
    for tool in &tools {
        assert_eq!(
            undescribed_published_fields(tool)?,
            Vec::<String>::new(),
            "{tool}"
        );
    }
    Ok(())
}

/// Un `outputSchema` n'existe encore nulle part ; l'audit le tient quand
/// même, pour que le premier outil qui en déclare un ne passe pas ses champs
/// sans description.
#[test]
fn an_undescribed_response_field_is_named_like_a_parameter() -> TestResult {
    let tool = json!({
        "name": PROBE,
        "inputSchema": {
            "type": "object",
            "properties": {
                "clip_id": { "type": "string", "description": "L'identifiant du clip." },
            },
        },
        "outputSchema": {
            "type": "object",
            "properties": { "history_position": { "type": "integer" } },
        },
    });
    assert_eq!(undescribed_published_fields(&tool)?, ["history_position"]);
    Ok(())
}
