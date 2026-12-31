//! Les lectures de Buffer (SV-370) : pour une clé, ses organisations et
//! leurs comptes reliés ; puis les posts publiés depuis l'instant demandé,
//! page par page, ou les quarante derniers quel que soit leur sort
//! (SV-372). Le connecteur Buffer (`connector.rs`) les porte au port de
//! Diffusion.

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::envelope;
use super::port::{BufferError, Graphql};
use super::survey::{Account, Post};
use super::wire::{self, AccountReply, ChannelsReply, PostsReply};

/// Borne une relève à mille posts par organisation : vingt pages de
/// cinquante, plus qu'il n'en faut pour trois mois.
const PAGES: usize = 20;

/// Ce qu'une clé relie : l'adresse de son compte Buffer s'il la dit, ses
/// comptes de réseau, et ses organisations.
pub(crate) type Organizations = (Option<String>, Vec<Account>, Vec<String>);

/// Les lectures, sur l'API que `graphql` joint.
#[derive(Clone)]
pub(crate) struct BufferClient {
    graphql: Arc<dyn Graphql>,
}

impl BufferClient {
    pub(crate) fn new(graphql: Arc<dyn Graphql>) -> Self {
        Self { graphql }
    }

    /// L'adresse du compte de `key`, ses comptes de réseau et ses
    /// organisations.
    pub(crate) async fn roster(&self, key: &SecretString) -> Result<Organizations, BufferError> {
        let reply: AccountReply = self.ask(key, wire::ACCOUNT, Value::Null).await?;
        let account = reply.account;
        let email = account.as_ref().and_then(|account| account.email.clone());
        let organizations = account.and_then(|account| account.organizations);
        let ids: Vec<String> = organizations
            .unwrap_or_default()
            .into_iter()
            .map(|organization| organization.id.unwrap_or_default())
            .collect();
        let mut accounts = Vec::new();
        for id in &ids {
            let reply: ChannelsReply = self.ask(key, wire::CHANNELS, json!({ "o": id })).await?;
            let channels = reply.channels.unwrap_or_default().into_iter();
            accounts.extend(channels.map(|channel| channel.account("", 0)));
        }
        Ok((email, accounts, ids))
    }

    /// Les posts des organisations `ids` publiés depuis `since`.
    pub(crate) async fn harvest(
        &self,
        key: &SecretString,
        ids: &[String],
        since: i64,
    ) -> Result<Vec<Post>, BufferError> {
        let mut posts = Vec::new();
        for id in ids {
            posts.extend(self.posts(key, id, since).await?);
        }
        Ok(posts)
    }

    /// Les posts de l'organisation `id` publiés depuis `since`, avec leur
    /// fiche (SV-435) ; sans elle si Buffer refuse l'un de ses champs.
    async fn posts(
        &self,
        key: &SecretString,
        id: &str,
        since: i64,
    ) -> Result<Vec<Post>, BufferError> {
        match self.read(key, (id, since), wire::POSTS).await {
            Err(BufferError::Refused(_)) => self.read(key, (id, since), wire::POSTS_BARE).await,
            read => read,
        }
    }

    /// Les posts de l'organisation `id` publiés depuis `since`, par
    /// `query`. Ils arrivent du plus récent au plus ancien : le premier
    /// trop vieux arrête la lecture.
    async fn read(
        &self,
        key: &SecretString,
        (id, since): (&str, i64),
        query: &str,
    ) -> Result<Vec<Post>, BufferError> {
        let mut posts = Vec::new();
        let mut after = Value::Null;
        for _ in 0..PAGES {
            let variables = json!({ "o": id, "after": after });
            let reply: PostsReply = self.ask(key, query, variables).await?;
            let Some(page) = reply.posts else {
                break;
            };
            let nodes = page.edges.unwrap_or_default().into_iter();
            for post in nodes.filter_map(|edge| edge.node?.post()) {
                if post.at < since {
                    return Ok(posts);
                }
                posts.push(post);
            }
            let info = page.page_info;
            match info.filter(|info| info.has_next_page == Some(true)) {
                Some(info) => after = Value::String(info.end_cursor.unwrap_or_default()),
                None => break,
            }
        }
        Ok(posts)
    }

    /// Porte `query` avec `variables` et `key`, et lit son `data`.
    pub(crate) async fn ask<T: DeserializeOwned>(
        &self,
        key: &SecretString,
        query: &str,
        variables: Value,
    ) -> Result<T, BufferError> {
        let bytes = self
            .graphql
            .post(key, envelope::body(query, &variables))
            .await?;
        envelope::data(&bytes)
    }
}
