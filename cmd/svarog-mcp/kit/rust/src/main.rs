//! {{titre}} : une extension Svarog (docs/extensions/).
//!
//! Un serveur MCP sur stdio, écrit avec le SDK MCP officiel. La fenêtre de
//! Svarog le lance depuis ce dossier, lit ses outils et en tire un
//! formulaire par outil, puis appelle l'outil avec les champs remplis, plus
//! un objet `svarog` : le serveur où monter, son jeton, le projet, la tête
//! de lecture et les clips choisis.
//!
//! Écris tes traces avec `eprintln!`, jamais `println!` : la sortie
//! standard porte MCP.

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
    Implementation, JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};

/// Le nom de l'outil, que `tools/call` attend.
const HELLO: &str = "hello";

/// L'extension : un serveur MCP sans état.
struct Extension;

/// L'outil, son titre et le schéma de ses arguments. Le champ `svarog`,
/// déclaré facultatif, n'est pas montré au formulaire.
fn hello() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "title": "Prénom", "default": "monde" },
            "svarog": { "type": "object" }
        }
    });
    let schema: JsonObject = serde_json::from_value(schema).unwrap_or_default();
    Tool::new(
        HELLO,
        "Dit où en est la fenêtre : la tête de lecture et les clips choisis.",
        schema,
    )
    .with_title("Dire bonjour")
}

/// La phrase de l'outil : la tête de lecture et le compte des clips choisis.
fn said(arguments: &JsonObject) -> String {
    let name = arguments.get("name").and_then(Value::as_str).unwrap_or("monde");
    let svarog = arguments.get("svarog");
    let playhead = svarog
        .and_then(|svarog| svarog.get("playhead"))
        .and_then(Value::as_str)
        .unwrap_or("0/1");
    let chosen = svarog
        .and_then(|svarog| svarog.get("selection"))
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    format!("Bonjour {name} : tête de lecture à {playhead} s, {chosen} clip(s) choisi(s).")
}

impl ServerHandler for Extension {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("{{nom}}", "0.1.0"))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(vec![hello()]))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if request.name != HELLO {
            let unknown = format!("outil inconnu : {}", request.name);
            return Ok(CallToolResult::error(vec![ContentBlock::text(unknown)]).into());
        }
        let arguments = request.arguments.unwrap_or_default();
        Ok(CallToolResult::success(vec![ContentBlock::text(said(&arguments))]).into())
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let running = Extension.serve(rmcp::transport::stdio()).await?;
    running.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{HELLO, hello, said};

    /// Les épreuves de l'extension : `cargo test` dans ce dossier.
    #[test]
    fn the_tool_says_where_the_window_is() {
        let arguments = json!({
            "name": "Ana",
            "svarog": { "playhead": "5/2", "selection": ["clip-1", "clip-2"] }
        });
        let arguments = serde_json::from_value(arguments).unwrap_or_default();
        let text = said(&arguments);
        assert!(text.contains("Ana") && text.contains("5/2") && text.contains("2 clip(s)"));
    }

    #[test]
    fn the_tool_is_published_with_its_title() {
        let tool = hello();
        assert_eq!(tool.name, HELLO);
        assert_eq!(tool.title.as_deref(), Some("Dire bonjour"));
    }
}
