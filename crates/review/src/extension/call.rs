//! Les appels qu'une extension lancée reçoit de la fenêtre, un à un, et
//! l'issue de chacun sur le tableau (`runner.rs`).
//!
//! **Une erreur de protocole laisse l'extension vivante** : un outil
//! inconnu, des arguments refusés, l'extension l'a dit et sert encore. Un
//! transport fermé, au contraire, est une extension morte.

use std::sync::atomic::{AtomicBool, Ordering};

use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::{Peer, RoleClient, ServiceError};
use serde_json::{Map, Value};
use tokio::sync::mpsc::UnboundedReceiver;

use super::blocks::{self, RENDER};
use super::board::{Board, Drawn, Outcome, Status};
use super::runner::{Bounds, Next, Order};

/// Les appels de la fenêtre, jusqu'à ce que l'un fasse tuer l'extension,
/// ou que la fenêtre parte.
pub(super) async fn pump(
    asked: &Asked<'_>,
    orders: &mut UnboundedReceiver<Order>,
    board: &Board,
) -> Next {
    while let Some(order) = orders.recv().await {
        let (tool, arguments) = match order {
            Order::Call(tool, arguments) => (tool, arguments),
            Order::Stop => continue,
            Order::Restart => return Next::Respawn,
        };
        board.write(|report| report.status = Status::Calling(tool.clone()));
        let (outcome, next, structured) = asked.call(&tool, arguments, orders).await;
        board.write(|report| {
            report.status = match &next {
                None => Status::Ready,
                Some(Next::Wait) => Status::Failed("l'extension s'est arrêtée".into()),
                Some(Next::Respawn | Next::Quit) => Status::Starting,
            };
            if tool == RENDER {
                report.drawn = drawn(outcome, structured);
            } else {
                report.last = Some((tool, outcome));
                report.drawn = Drawn::Wanted;
            }
        });
        if let Some(next) = next {
            return next;
        }
    }
    Next::Quit
}

/// Ce qu'un appel lit de sa tâche : l'extension, ses bornes, et le
/// drapeau d'un message trop gros.
pub(super) struct Asked<'a> {
    pub(super) peer: &'a Peer<RoleClient>,
    pub(super) bounds: Bounds,
    pub(super) over: &'a AtomicBool,
}

impl Asked<'_> {
    /// Appelle `tool`, jusqu'à sa réponse, son délai, ou un arrêt que
    /// `orders` porte ; son issue, et ce que la tâche fait ensuite si
    /// l'extension ne sert plus.
    async fn call(
        &self,
        tool: &str,
        arguments: Map<String, Value>,
        orders: &mut UnboundedReceiver<Order>,
    ) -> (Outcome, Option<Next>, Option<Value>) {
        let params = CallToolRequestParams::new(tool.to_owned()).with_arguments(arguments);
        let called = self.peer.call_tool(params);
        let deadline = tokio::time::sleep(self.bounds.call);
        tokio::pin!(called, deadline);
        loop {
            tokio::select! {
                answered = &mut called => return self.answered(answered),
                () = &mut deadline => return (Outcome::TimedOut, Some(Next::Respawn), None),
                order = orders.recv() => match order {
                    Some(Order::Stop) => return (Outcome::Stopped, Some(Next::Respawn), None),
                    None => return (Outcome::Stopped, Some(Next::Quit), None),
                    Some(Order::Call(..) | Order::Restart) => {}
                },
            }
        }
    }

    /// L'issue de la réponse `answered`, et son contenu structuré.
    fn answered(
        &self,
        answered: Result<CallToolResult, ServiceError>,
    ) -> (Outcome, Option<Next>, Option<Value>) {
        match answered {
            Ok(result) => (outcome(&result), None, result.structured_content),
            Err(_) if self.over.load(Ordering::Acquire) => {
                (Outcome::TooLarge, Some(Next::Respawn), None)
            }
            Err(ServiceError::McpError(error)) => (Outcome::Lost(error.message.into()), None, None),
            Err(error) => (Outcome::Lost(error.to_string()), Some(Next::Wait), None),
        }
    }
}

/// Le panneau que `panel_render` rend : ses blocs, lus dans son contenu
/// structuré, sinon dans son texte ; ou pourquoi il n'en a pas.
fn drawn(outcome: Outcome, structured: Option<Value>) -> Drawn {
    let refused = |why: &str| Drawn::Refused(why.to_owned());
    match outcome {
        Outcome::Answered { text, error: true } => Drawn::Refused(text),
        Outcome::Answered { text, error: false } => {
            let value = structured.or_else(|| serde_json::from_str(&text).ok());
            value.map_or_else(
                || refused("la réponse n'est pas un objet JSON"),
                |value| blocks::read(value).map_or_else(Drawn::Refused, Drawn::Shown),
            )
        }
        Outcome::Stopped => refused("arrêté"),
        Outcome::TimedOut => refused("trop long : l'extension a été arrêtée"),
        Outcome::TooLarge => refused("réponse de plus de 1 Mio"),
        Outcome::Lost(reason) => Drawn::Refused(reason),
    }
}

/// Le texte de `result`, ses blocs de texte l'un sous l'autre ; son
/// contenu structuré s'il n'en a aucun.
fn outcome(result: &CallToolResult) -> Outcome {
    let texts: Vec<&str> = result
        .content
        .iter()
        .filter_map(|block| block.as_text().map(|text| text.text.as_str()))
        .collect();
    let text = if texts.is_empty() {
        result
            .structured_content
            .as_ref()
            .map(Value::to_string)
            .unwrap_or_default()
    } else {
        texts.join("\n")
    };
    Outcome::Answered {
        text,
        error: result.is_error.unwrap_or(false),
    }
}
