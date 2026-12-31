//! Les posts de Buffer que Diffusion suit et change (SV-372, SV-409) : les
//! quarante derniers d'une organisation quel que soit leur sort, et les
//! deux gestes qui les changent, créer et supprimer.

use serde::Deserialize;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::client::BufferClient;
use super::paris;
use super::port::BufferError;
use crate::publish::Queued;

/// Les quarante derniers posts d'une organisation, quel que soit leur sort.
const QUEUE: &str = r"query Queue($o: OrganizationId!) {
  posts(first: 40, input: { organizationId: $o, sort: [{ field: dueAt, direction: desc }],
    filter: { status: [scheduled, sending, sent, error, needs_approval] } }) {
    edges { node { id status dueAt sentAt text externalLink channelId error { message } } }
  }
}";

/// Les unions d'erreur partagent l'interface `MutationError`, qui porte
/// `message`.
const CREATE: &str = r"mutation Create($input: CreatePostInput!) {
  createPost(input: $input) { ... on PostActionSuccess { post { id } } ... on MutationError { message } }
}";

const DELETE: &str = r"mutation Delete($id: PostId!) {
  deletePost(input: { id: $id }) { ... on DeletePostSuccess { id } ... on MutationError { message } }
}";

impl BufferClient {
    /// Les quarante derniers posts des organisations `ids`.
    pub(crate) async fn queue(
        &self,
        key: &SecretString,
        ids: &[String],
    ) -> Result<Vec<Queued>, BufferError> {
        let mut queued = Vec::new();
        for id in ids {
            let reply: QueueReply = self.ask(key, QUEUE, json!({ "o": id })).await?;
            let edges = reply
                .posts
                .and_then(|posts| posts.edges)
                .unwrap_or_default();
            let nodes = edges.into_iter().filter_map(|edge| edge.node);
            queued.extend(nodes.map(QueueNode::queued));
        }
        Ok(queued)
    }

    /// Crée le post `input` avec `key` ; rend l'identifiant que Buffer lui
    /// donne, vide s'il n'en dit pas (SV-435).
    pub(crate) async fn create(
        &self,
        key: &SecretString,
        input: Value,
    ) -> Result<String, BufferError> {
        let reply: Value = self.ask(key, CREATE, json!({ "input": input })).await?;
        let created = &reply["createPost"];
        if created["post"].is_object() {
            return Ok(text(&created["post"]["id"]));
        }
        Err(BufferError::Refused(text(&created["message"])))
    }

    /// Supprime le post `id` avec `key`.
    pub(crate) async fn delete(&self, key: &SecretString, id: &str) -> Result<(), BufferError> {
        let reply: Value = self.ask(key, DELETE, json!({ "id": id })).await?;
        let deleted = &reply["deletePost"];
        if text(&deleted["id"]).is_empty() {
            return Err(BufferError::Refused(text(&deleted["message"])));
        }
        Ok(())
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

#[derive(Deserialize)]
struct QueueReply {
    #[serde(default)]
    posts: Option<QueuePage>,
}

#[derive(Deserialize)]
struct QueuePage {
    #[serde(default)]
    edges: Option<Vec<QueueEdge>>,
}

#[derive(Deserialize)]
struct QueueEdge {
    #[serde(default)]
    node: Option<QueueNode>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct QueueNode {
    id: Option<String>,
    status: Option<String>,
    due_at: Option<String>,
    sent_at: Option<String>,
    text: Option<String>,
    external_link: Option<String>,
    channel_id: Option<String>,
    error: Option<Reason>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Reason {
    message: Option<String>,
}

impl QueueNode {
    /// Le post, daté de son envoi, sinon de son échéance.
    fn queued(self) -> Queued {
        let date = |text: Option<&String>| text.and_then(|text| paris::parse(text));
        Queued {
            at: date(self.sent_at.as_ref()).or_else(|| date(self.due_at.as_ref())),
            id: self.id.unwrap_or_default(),
            channel: self.channel_id.unwrap_or_default(),
            status: self.status.unwrap_or_default(),
            text: self.text.unwrap_or_default(),
            link: self.external_link.unwrap_or_default(),
            reason: self
                .error
                .and_then(|reason| reason.message)
                .unwrap_or_default(),
            key: 0,
            connector: String::new(),
        }
    }
}
