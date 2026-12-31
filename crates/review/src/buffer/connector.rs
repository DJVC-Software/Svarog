//! Buffer derrière le port de Diffusion (SV-495) : ses lectures et ses
//! gestes (`client.rs`, `post.rs`) portés tels quels, ses erreurs dites
//! dans la langue commune des connecteurs, sans rien perdre de leurs
//! messages. Ses organisations voyagent dans le [`Roster`] : les posts se
//! lisent sans redemander le compte.

use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::client::BufferClient;
use super::port::{BufferError, Graphql};
use crate::connector::{
    BUFFER, Call, Capability, Card, Connector, ConnectorError, Draft, Fault, Roster,
};
use crate::publish::{Queued, body};

use super::survey::Post;

/// Le nom d'usage de Buffer.
const NAME: &str = "Buffer";
/// La page où Buffer donne les clés d'API.
const KEY_PAGE: &str = "https://publish.buffer.com/settings/api";

/// Le connecteur Buffer, sur l'API que `graphql` joint.
#[derive(Clone)]
pub(crate) struct BufferConnector {
    client: BufferClient,
}

impl BufferConnector {
    pub(crate) fn new(graphql: Arc<dyn Graphql>) -> Self {
        Self {
            client: BufferClient::new(graphql),
        }
    }
}

impl From<BufferError> for ConnectorError {
    fn from(error: BufferError) -> Self {
        let fault = match error {
            BufferError::KeyRefused => Fault::KeyRefused,
            BufferError::Unreachable(why) => Fault::Unreachable(why),
            BufferError::Throttled => Fault::Throttled,
            BufferError::Down(code) => Fault::Down(code),
            BufferError::Status(code) => Fault::Status(code),
            BufferError::Unreadable(why) => Fault::Unreadable(why),
            BufferError::Refused(why) => Fault::Refused(why),
        };
        Self::new(NAME, fault)
    }
}

/// La fiche de Buffer : tout, sauf les abonnés, que son API ne rend pas.
fn card() -> Card {
    Card {
        id: BUFFER.to_owned(),
        name: NAME.to_owned(),
        glyph: ('B', [120, 160, 240]),
        key_page: KEY_PAGE.to_owned(),
        can: vec![
            Capability::Accounts,
            Capability::Publish,
            Capability::Schedule,
            Capability::Status,
            Capability::Delete,
            Capability::PostFigures,
        ],
        why: vec![(
            Capability::AccountFigures,
            "l'API de Buffer ne rend pas les abonnés d'un compte".to_owned(),
        )],
        ..Card::default()
    }
}

impl Connector for BufferConnector {
    fn card(&self) -> Card {
        card()
    }

    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async move {
            let (owner, accounts, scopes) = self.client.roster(key).await?;
            Ok(Roster {
                owner,
                accounts,
                scopes,
            })
        })
    }

    fn harvest<'a>(
        &'a self,
        key: &'a SecretString,
        roster: &'a Roster,
        since: i64,
    ) -> Call<'a, Vec<Post>> {
        Box::pin(async move { Ok(self.client.harvest(key, &roster.scopes, since).await?) })
    }

    fn queue<'a>(&'a self, key: &'a SecretString, roster: &'a Roster) -> Call<'a, Vec<Queued>> {
        Box::pin(async move { Ok(self.client.queue(key, &roster.scopes).await?) })
    }

    fn publish<'a>(&'a self, key: &'a SecretString, draft: Draft<'a>) -> Call<'a, String> {
        Box::pin(async move {
            let input = body::create(draft.account, draft.request, draft.assets);
            Ok(self.client.create(key, input).await?)
        })
    }

    fn delete<'a>(&'a self, key: &'a SecretString, id: &'a str) -> Call<'a, ()> {
        Box::pin(async move { Ok(self.client.delete(key, id).await?) })
    }
}
