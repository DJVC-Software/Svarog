//! Le connecteur d'une extension (SV-498) : le port de SV-495, chaque
//! méthode un outil MCP de l'extension, aux noms et schémas fixés
//! (`docs/extensions/connecteur.md`).
//!
//! **La clé part à l'appel, jamais avant** : elle est lue au trousseau
//! par Diffusion, comme celle de tout connecteur, et n'entre que dans les
//! arguments de l'appel, sur le tube de l'extension. L'extension ne la
//! garde pas, et aucune erreur rendue ici ne la porte.

use std::sync::Arc;

use rmcp::model::CallToolResult;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use svarog_platform::secret::SecretString;

use super::line::{Line, Lost};
use super::wire::{self, WireAudience, WirePosts, WirePublished, WireQueue, WireRoster};
use crate::buffer::{Account, Post};
use crate::connector::{Audience, Call, Card, Connector, ConnectorError, Draft, Fault, Roster};
use crate::extension::start::Start;
use crate::publish::{Kind, Queued};

/// Le connecteur d'une extension : sa fiche, tirée du manifeste, et son
/// processus.
pub(crate) struct Outlet<S: Start> {
    pub(crate) card: Card,
    pub(crate) line: Arc<Line<S>>,
}

impl<S: Start> Outlet<S> {
    /// Appelle `tool` avec `key` et `arguments`, et lit sa réponse.
    async fn ask<T: DeserializeOwned>(
        &self,
        tool: &str,
        key: &SecretString,
        mut arguments: Map<String, Value>,
    ) -> Result<T, ConnectorError> {
        let service = self.card.name.clone();
        let failed = |fault| ConnectorError::new(service.clone(), fault);
        arguments.insert("key".into(), key.expose_secret().into());
        let result = self.line.call(tool, arguments).await.map_err(|lost| {
            failed(match lost {
                Lost::Gone(why) => Fault::Unreachable(format!("l'extension : {why}")),
                Lost::Said(why) => Fault::Refused(why),
            })
        })?;
        let refused = result.is_error.unwrap_or(false);
        let (structured, text) = read(result);
        if refused {
            return Err(failed(wire::fault(structured.as_ref(), text)));
        }
        let value = match structured {
            Some(value) => value,
            None => serde_json::from_str(&text)
                .map_err(|error| failed(Fault::Unreadable(error.to_string())))?,
        };
        serde_json::from_value(value).map_err(|error| failed(Fault::Unreadable(error.to_string())))
    }
}

/// Le contenu structuré de `result`, et ses blocs de texte joints.
fn read(result: CallToolResult) -> (Option<Value>, String) {
    let texts: Vec<String> = result
        .content
        .into_iter()
        .filter_map(|block| block.as_text().map(|text| text.text.clone()))
        .collect();
    (result.structured_content, texts.join("\n"))
}

/// Les arguments `value`, un objet.
fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// Le compte tel que l'extension le connaît.
fn account(account: &Account) -> Value {
    json!({
        "id": account.id,
        "name": account.name,
        "network": account.network,
        "handle": account.handle,
    })
}

impl<S: Start> Connector for Outlet<S> {
    fn card(&self) -> Card {
        self.card.clone()
    }

    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async move {
            let wire: WireRoster = self.ask("connector_roster", key, Map::new()).await?;
            Ok(Roster {
                owner: wire.owner,
                accounts: wire.accounts.into_iter().map(Account::from).collect(),
                scopes: wire.scopes,
            })
        })
    }

    fn harvest<'a>(
        &'a self,
        key: &'a SecretString,
        roster: &'a Roster,
        since: i64,
    ) -> Call<'a, Vec<Post>> {
        Box::pin(async move {
            let arguments = object(json!({ "since": since, "scopes": roster.scopes }));
            let wire: WirePosts = self.ask("connector_harvest", key, arguments).await?;
            Ok(wire.posts.into_iter().map(Post::from).collect())
        })
    }

    fn queue<'a>(&'a self, key: &'a SecretString, roster: &'a Roster) -> Call<'a, Vec<Queued>> {
        Box::pin(async move {
            let arguments = object(json!({ "scopes": roster.scopes }));
            let wire: WireQueue = self.ask("connector_queue", key, arguments).await?;
            Ok(wire.queue.into_iter().map(Queued::from).collect())
        })
    }

    fn publish<'a>(&'a self, key: &'a SecretString, draft: Draft<'a>) -> Call<'a, String> {
        Box::pin(async move {
            let arguments = object(published(&draft));
            let wire: WirePublished = self.ask("connector_publish", key, arguments).await?;
            Ok(wire.id)
        })
    }

    fn delete<'a>(&'a self, key: &'a SecretString, id: &'a str) -> Call<'a, ()> {
        Box::pin(async move {
            let _answer: Value = self
                .ask("connector_delete", key, object(json!({ "id": id })))
                .await?;
            Ok(())
        })
    }

    fn audience<'a>(&'a self, key: &'a SecretString, of: &'a Account) -> Call<'a, Audience> {
        Box::pin(async move {
            let arguments = object(json!({ "account": account(of) }));
            let wire: WireAudience = self.ask("connector_audience", key, arguments).await?;
            Ok(wire.into())
        })
    }
}

/// Les arguments de `connector_publish`.
fn published(draft: &Draft<'_>) -> Value {
    let assets: Vec<Value> = draft
        .assets
        .iter()
        .map(|(media, url)| {
            let media = match media {
                crate::publish::Media::Video => "video",
                crate::publish::Media::Image => "image",
            };
            json!({ "media": media, "url": url })
        })
        .collect();
    let kind: Kind = draft.request.kind;
    json!({
        "account": account(draft.account),
        "text": draft.request.caption,
        "kind": kind.wire(),
        "when": draft.request.when,
        "ai": draft.request.ai,
        "assets": assets,
    })
}
