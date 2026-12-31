//! Les épreuves des chiffres Buffer, sans réseau : un faux [`Graphql`]
//! répond à la place de Buffer. Il sert aussi aux épreuves de l'onglet.

mod board;
mod client;
mod daily;
mod keys;
mod sheet;

use std::sync::Arc;

use serde_json::{Value, json};
use svarog_platform::secret::SecretString;
use tokio::sync::Semaphore;

use super::connector::BufferConnector;
use super::harvest::Harvest;
use super::keys::BufferKeys;
use super::paris;
use super::port::{BufferError, Graphql, Reply};
use super::survey::{Account, Post, Survey};
use crate::connector::{self, Connectors, Keychain};

/// Ce que le faux répond à une requête : la clé, puis le corps GraphQL.
pub(crate) type Answer = dyn Fn(&str, &Value) -> Result<Value, BufferError> + Send + Sync;

/// Le faux Buffer : `answer` donne le `data` de chaque requête, et rien ne
/// répond tant que `gate` n'a pas de jeton.
pub(crate) struct Fake {
    answer: Box<Answer>,
    gate: Arc<Semaphore>,
}

impl Fake {
    /// Un faux qui répond aussitôt.
    pub(crate) fn new(
        answer: impl Fn(&str, &Value) -> Result<Value, BufferError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            answer: Box::new(answer),
            gate: Arc::new(Semaphore::new(Semaphore::MAX_PERMITS)),
        }
    }

    /// Un faux qui ne répond qu'une fois la barrière rendue levée.
    pub(crate) fn held(
        answer: impl Fn(&str, &Value) -> Result<Value, BufferError> + Send + Sync + 'static,
    ) -> (Self, Arc<Semaphore>) {
        let gate = Arc::new(Semaphore::new(0));
        let fake = Self {
            answer: Box::new(answer),
            gate: Arc::clone(&gate),
        };
        (fake, gate)
    }
}

impl Graphql for Fake {
    fn post<'a>(&'a self, key: &'a SecretString, body: Vec<u8>) -> Reply<'a> {
        Box::pin(async move {
            // Le jeton revient à la barrière dès la réponse : une fois
            // levée, elle laisse passer toutes les requêtes.
            let _pass = self
                .gate
                .acquire()
                .await
                .map_err(|_| BufferError::Unreachable("barrière fermée".into()))?;
            let body: Value = serde_json::from_slice(&body)
                .map_err(|error| BufferError::Unreadable(error.to_string()))?;
            let data = (self.answer)(key.expose_secret(), &body)?;
            Ok(json!({ "data": data }).to_string().into_bytes())
        })
    }
}

/// Le nom de la requête que `body` porte : `account`, `channels` ou
/// `posts`.
pub(crate) fn query_of(body: &Value) -> &'static str {
    let query = body["query"].as_str().unwrap_or_default();
    if query.contains("channels(") {
        "channels"
    } else if query.contains("posts(") {
        "posts"
    } else {
        "account"
    }
}

/// Un Buffer d'une organisation, qui porte `accounts` (identifiant, réseau)
/// et `posts` (compte, instant, vues, j'aime), sur une seule page.
pub(crate) fn world(
    accounts: &[(&str, &str)],
    posts: &[(&str, i64, f64, f64)],
) -> impl Fn(&str, &Value) -> Result<Value, BufferError> + Send + Sync + 'static {
    let channels: Vec<Value> = accounts
        .iter()
        .map(|(id, network)| json!({ "id": id, "name": id, "service": network, "isDisconnected": false }))
        .collect();
    let edges: Vec<Value> = posts.iter().map(|post| edge(*post)).collect();
    move |_key, body| {
        Ok(match query_of(body) {
            "channels" => json!({ "channels": channels }),
            "posts" => json!({ "posts": { "edges": edges, "pageInfo": { "hasNextPage": false } } }),
            _ => {
                json!({ "account": { "email": "moi@exemple.fr", "organizations": [{ "id": "org" }] } })
            }
        })
    }
}

/// Un post sur le fil de Buffer.
pub(crate) fn edge((channel, at, views, likes): (&str, i64, f64, f64)) -> Value {
    let sent = paris::rfc3339(at);
    json!({ "node": { "channelId": channel, "sentAt": sent, "metrics": [
        { "type": "views", "value": views, "unit": "count" },
        { "type": "likes", "value": likes, "unit": "count" },
        { "type": "engagementRate", "value": 99.0, "unit": "percentage" },
    ] } })
}

/// Un compte de `network`, nommé `id`.
pub(crate) fn account(id: &str, network: &str) -> Account {
    Account {
        id: id.into(),
        name: id.into(),
        network: network.into(),
        ..Account::default()
    }
}

/// Un post de `account` à l'instant `at`, de `views` vues et `likes`
/// j'aime.
pub(crate) fn post(account: &str, at: i64, views: f64, likes: f64) -> Post {
    Post {
        account: account.into(),
        at,
        harvest: Harvest {
            posts: 1,
            views,
            reactions: likes,
            ..Harvest::default()
        },
        sheet: super::survey::Sheet::default(),
    }
}

/// Une relève à l'instant `at`.
pub(crate) fn survey(at: i64, accounts: Vec<Account>, posts: Vec<Post>) -> Survey {
    Survey {
        accounts,
        posts,
        failures: Vec::new(),
        at,
    }
}

/// Buffer, seul connecteur branché, sur `graphql`.
pub(crate) fn connectors(graphql: Arc<dyn Graphql>) -> Connectors {
    let mut connectors = Connectors::default();
    connectors.plug(Arc::new(BufferConnector::new(graphql)));
    connectors
}

/// Les clés Buffer `raw`, dans cet ordre.
pub(crate) fn chain(raw: &[&str]) -> Keychain {
    let mut keys = BufferKeys::default();
    for key in raw {
        // Les clés des épreuves sont bien formées et distinctes.
        let _added = keys.add(key);
    }
    Keychain::buffer(keys)
}

/// La relève des clés Buffer `raw` sur `graphql`, des posts publiés
/// depuis `since`, à l'instant `at`.
pub(crate) async fn surveyed(
    graphql: impl Graphql,
    raw: &[&str],
    (since, at): (i64, i64),
) -> Survey {
    connector::survey(connectors(Arc::new(graphql)), chain(raw), (since, at)).await
}
