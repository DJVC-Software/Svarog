//! Upload-Post derrière le port de Diffusion (SV-496) : une clé d'API, les
//! comptes de chacun de ses profils. Il sait tout ce que le port demande :
//! les comptes, publier ou programmer (`scheduled_date`) depuis les liens
//! publics du site Svarog, la file, l'annulation d'un envoi programmé, les
//! chiffres des envois et les abonnés.

use std::sync::Arc;

use reqwest::Method;
use serde_json::Value;
use svarog_platform::secret::SecretString;

use super::api::{Api, BASE};
use super::read::{self, UPLOAD_POST};
use super::{figures, send};
use crate::buffer::{Account, Post};
use crate::connector::{
    Audience, Call, Capability, Card, Connector, ConnectorError, Draft, Fault, Roster,
};
use crate::publish::Queued;
use crate::web::{Ask, Web};

/// Son nom d'usage.
const NAME: &str = "Upload-Post";

/// Le connecteur Upload-Post.
pub(crate) struct UploadPost {
    api: Api,
}

impl UploadPost {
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

/// Un échec d'Upload-Post.
fn failed(fault: Fault) -> ConnectorError {
    ConnectorError::new(NAME, fault)
}

/// La fiche : tout ce que le port demande.
fn card() -> Card {
    Card {
        id: UPLOAD_POST.to_owned(),
        name: NAME.to_owned(),
        glyph: ('U', [46, 134, 222]),
        key_page: "https://app.upload-post.com".to_owned(),
        can: Capability::ALL.to_vec(),
        ..Card::default()
    }
}

impl Connector for UploadPost {
    fn card(&self) -> Card {
        card()
    }

    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async move {
            let accounts = read::accounts(&self.api, key).await.map_err(failed)?;
            Ok(Roster {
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
            let read = figures::posts(&self.api, key, &roster.accounts, since).await;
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
            let ask = Ask {
                method: Method::DELETE,
                ..Ask::get(format!("/api/uploadposts/schedule/{id}"))
            };
            let cancelled: Result<Value, Fault> = self.api.call(key, ask).await;
            cancelled.map(|_| ()).map_err(failed)
        })
    }

    fn audience<'a>(&'a self, key: &'a SecretString, account: &'a Account) -> Call<'a, Audience> {
        Box::pin(async move {
            figures::audience(&self.api, key, account)
                .await
                .map_err(failed)
        })
    }
}
