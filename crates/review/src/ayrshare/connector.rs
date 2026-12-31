//! Ayrshare derrière le port de Diffusion (SV-496) : une clé d'API, les
//! comptes reliés à son profil. Il sait tout ce que le port demande : les
//! comptes, publier ou programmer depuis les liens publics du site Svarog,
//! la file (l'historique), la suppression, les chiffres des posts et les
//! abonnés.

use std::sync::Arc;

use reqwest::Method;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::api::{Api, BASE};
use super::roster::{self, AYRSHARE};
use super::{read, send};
use crate::buffer::{Account, Post};
use crate::connector::{
    Audience, Call, Capability, Card, Connector, ConnectorError, Draft, Fault, Roster,
};
use crate::publish::Queued;
use crate::web::{Ask, Web};

/// Son nom d'usage.
const NAME: &str = "Ayrshare";

/// Le connecteur Ayrshare.
pub(crate) struct Ayrshare {
    api: Api,
}

impl Ayrshare {
    /// Le connecteur, ses requêtes par `web`.
    pub(crate) fn new(web: Arc<Web>) -> Self {
        Self::at(web, BASE)
    }

    /// Le connecteur qui joint l'API sous `base`.
    pub(crate) fn at(web: Arc<Web>, base: &str) -> Self {
        Self {
            api: Api::new(web, base),
        }
    }
}

/// Un échec d'Ayrshare.
fn failed(fault: Fault) -> ConnectorError {
    ConnectorError::new(NAME, fault)
}

/// La fiche : tout ce que le port demande.
fn card() -> Card {
    Card {
        id: AYRSHARE.to_owned(),
        name: NAME.to_owned(),
        glyph: ('A', [40, 167, 105]),
        key_page: "https://app.ayrshare.com".to_owned(),
        can: Capability::ALL.to_vec(),
        ..Card::default()
    }
}

impl Connector for Ayrshare {
    fn card(&self) -> Card {
        card()
    }

    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async move {
            let (accounts, owner) = roster::accounts(&self.api, key).await.map_err(failed)?;
            Ok(Roster {
                owner,
                accounts,
                ..Roster::default()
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
            let read = read::posts(&self.api, key, &roster.accounts, since).await;
            read.map_err(failed)
        })
    }

    fn queue<'a>(&'a self, key: &'a SecretString, roster: &'a Roster) -> Call<'a, Vec<Queued>> {
        Box::pin(async move {
            let read = read::queue(&self.api, key, &roster.accounts).await;
            read.map_err(failed)
        })
    }

    fn publish<'a>(&'a self, key: &'a SecretString, draft: Draft<'a>) -> Call<'a, String> {
        Box::pin(async move { send::send(&self.api, key, draft).await.map_err(failed) })
    }

    fn delete<'a>(&'a self, key: &'a SecretString, id: &'a str) -> Call<'a, ()> {
        Box::pin(async move {
            let ask = Ask::json(Method::DELETE, "/post", json!({ "id": id }));
            let deleted: Result<Value, Fault> = self.api.call(key, ask).await;
            deleted.map(|_| ()).map_err(failed)
        })
    }

    fn audience<'a>(&'a self, key: &'a SecretString, account: &'a Account) -> Call<'a, Audience> {
        Box::pin(async move {
            read::audience(&self.api, key, account)
                .await
                .map_err(failed)
        })
    }
}
