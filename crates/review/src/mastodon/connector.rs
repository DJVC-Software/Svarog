//! Mastodon derrière le port de Diffusion (SV-497) : un jeton d'accès par
//! compte, sur l'instance que la clé nomme. Il sait tout ce que le port
//! demande : les comptes (`verify_credentials`), publier avec des médias
//! envoyés depuis le poste, programmer (`scheduled_at`), la file, la
//! suppression d'un post programmé, les chiffres des posts et les
//! abonnés.

use std::sync::Arc;
use std::time::Duration;

use reqwest::Method;
use serde_json::json;
use svarog_platform::secret::SecretString;

use super::api::{Api, Ask};
use super::key::{Login, host, login};
use super::wire::{Created, Credential};
use super::{media, read};
use crate::buffer::{Account, Post, rfc3339};
use crate::connector::{
    Audience, Call, Capability, Card, Connector, ConnectorError, Draft, Fault, Roster,
};
use crate::publish::{Kind, Queued};
use crate::web::Web;

/// L'identifiant du connecteur, qui nomme sa clé au trousseau.
pub(crate) const MASTODON: &str = "mastodon";
/// Son nom d'usage.
const NAME: &str = "Mastodon";
/// Les médias d'un post, au plus.
const MEDIA_MAX: usize = 4;
/// Ce qu'on attend entre deux relectures d'un média en traitement.
const PAUSE: Duration = Duration::from_secs(2);

/// Le connecteur Mastodon.
pub(crate) struct Mastodon {
    api: Api,
    pause: Duration,
}

impl Mastodon {
    /// Le connecteur, ses requêtes par `web`.
    pub(crate) fn new(web: Arc<Web>) -> Self {
        Self::pausing(web, PAUSE)
    }

    /// Le connecteur, qui relit un média en traitement toutes les `pause`.
    pub(crate) const fn pausing(web: Arc<Web>, pause: Duration) -> Self {
        Self {
            api: Api { web },
            pause,
        }
    }

    /// Le compte du jeton de `login`.
    async fn me(&self, login: &Login) -> Result<Credential, Fault> {
        let ask = Ask::get("/api/v1/accounts/verify_credentials");
        Ok(self.api.call(login, ask).await?.1)
    }

    /// Publie `draft` : ses fichiers joints, puis le post.
    async fn post(&self, login: &Login, draft: Draft<'_>) -> Result<String, Fault> {
        let request = draft.request;
        if request.kind == Kind::Story {
            return Err(Fault::Refused("Mastodon n'a pas de story".into()));
        }
        if request.files.len() > MEDIA_MAX {
            return Err(Fault::Refused(format!(
                "{MEDIA_MAX} médias au plus par post"
            )));
        }
        let mut ids = Vec::new();
        for file in &request.files {
            ids.push(media::attach(&self.api, login, file, self.pause).await?);
        }
        let mut body = json!({ "status": request.caption, "media_ids": ids });
        if let Some(when) = request.when {
            body["scheduled_at"] = json!(rfc3339(when));
        }
        let ask = Ask {
            method: Method::POST,
            path: "/api/v1/statuses",
            body: Some((body.to_string().into_bytes(), "application/json".into())),
        };
        let (_, created): (u16, Created) = self.api.call(login, ask).await?;
        Ok(created.id)
    }
}

/// Un échec de Mastodon.
fn failed(fault: Fault) -> ConnectorError {
    ConnectorError::new(NAME, fault)
}

/// La fiche : tout ce que le port demande.
fn card() -> Card {
    Card {
        id: MASTODON.to_owned(),
        name: NAME.to_owned(),
        glyph: ('M', [99, 100, 255]),
        key_page: "https://mastodon.social/settings/applications".to_owned(),
        can: Capability::ALL.to_vec(),
        network: "mastodon".to_owned(),
        key_hint: "jeton@instance".to_owned(),
        reads_files: true,
        ..Card::default()
    }
}

/// Le compte de `me`, sur l'instance de `base`.
fn account(me: &Credential, base: &str) -> Account {
    let host = host(base);
    let name = if me.display_name.is_empty() {
        &me.username
    } else {
        &me.display_name
    };
    Account {
        id: format!("{MASTODON}:{host}:{}", me.id),
        name: name.clone(),
        network: "mastodon".to_owned(),
        handle: format!("@{}@{host}", me.username),
        avatar: me.avatar.clone(),
        ..Account::default()
    }
}

impl Connector for Mastodon {
    fn card(&self) -> Card {
        card()
    }

    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async move {
            let login = login(key).map_err(failed)?;
            let me = self.me(&login).await.map_err(failed)?;
            let account = account(&me, &login.base);
            Ok(Roster {
                owner: Some(account.handle.clone()),
                accounts: vec![account],
                scopes: vec![me.id],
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
            let (Some(id), Some(account)) = (roster.scopes.first(), roster.accounts.first()) else {
                return Ok(Vec::new());
            };
            let login = login(key).map_err(failed)?;
            let read = read::posts(&self.api, &login, (id, &account.id), since).await;
            read.map_err(failed)
        })
    }

    fn queue<'a>(&'a self, key: &'a SecretString, roster: &'a Roster) -> Call<'a, Vec<Queued>> {
        Box::pin(async move {
            let (Some(id), Some(account)) = (roster.scopes.first(), roster.accounts.first()) else {
                return Ok(Vec::new());
            };
            let login = login(key).map_err(failed)?;
            read::queue(&self.api, &login, (id, &account.id))
                .await
                .map_err(failed)
        })
    }

    fn publish<'a>(&'a self, key: &'a SecretString, draft: Draft<'a>) -> Call<'a, String> {
        Box::pin(async move {
            let login = login(key).map_err(failed)?;
            self.post(&login, draft).await.map_err(failed)
        })
    }

    fn delete<'a>(&'a self, key: &'a SecretString, id: &'a str) -> Call<'a, ()> {
        Box::pin(async move {
            let login = login(key).map_err(failed)?;
            let path = format!("/api/v1/scheduled_statuses/{id}");
            let ask = Ask {
                method: Method::DELETE,
                path: &path,
                body: None,
            };
            let deleted: Result<(u16, serde_json::Value), Fault> = self.api.call(&login, ask).await;
            deleted.map(|_| ()).map_err(failed)
        })
    }

    fn audience<'a>(&'a self, key: &'a SecretString, _account: &'a Account) -> Call<'a, Audience> {
        Box::pin(async move {
            let login = login(key).map_err(failed)?;
            let me = self.me(&login).await.map_err(failed)?;
            Ok(Audience {
                followers: me.followers_count,
            })
        })
    }
}
