//! Une publication envoyée (SV-372) : chaque fichier déposé sur le site,
//! puis un post par compte choisi, par son connecteur (SV-495) et avec la
//! clé qui le porte. Un refus n'arrête pas les autres comptes : il
//! remonte, compte par compte, avec le nombre de posts créés. Un
//! connecteur qui ne sait pas publier, ou programmer, n'est pas appelé :
//! sa raison est le refus. Un connecteur qui envoie lui-même les
//! fichiers du poste (Mastodon, `YouTube`) se passe du site (SV-497).

use std::path::Path;
use std::sync::Arc;

use super::body::Asset;
use super::request::{Kind, Media, Request, media_of};
use super::site::SiteConfig;
use super::upload::{Links, Uploader};
use crate::buffer::Account;
use crate::connector::{Capability, ConnectorError, Connectors, Draft, Keychain};

/// Ce qu'une publication demande, la saisie déjà jugée.
pub(crate) struct Sending {
    pub request: Request,
    /// Les comptes choisis.
    pub accounts: Vec<Account>,
    /// Les clés, connecteur par connecteur : celle d'un compte est à son
    /// rang.
    pub keys: Keychain,
    pub site: SiteConfig,
}

/// Ce qu'une publication a fait.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Sent {
    pub created: usize,
    /// Les identifiants des posts créés, quand leur service les dit
    /// (SV-435).
    pub posts: Vec<String>,
    /// Ce qui a été refusé, compte par compte, ou le dépôt d'un fichier.
    pub refusals: Vec<String>,
}

/// Envoie `sending` : les dépôts sur le site par `uploader`, puis les
/// posts par le connecteur de chaque compte.
pub(crate) async fn send(
    connectors: Connectors,
    uploader: Arc<dyn Uploader>,
    sending: Sending,
) -> Sent {
    let deposited = match deposit(&connectors, &*uploader, &sending).await {
        Ok(deposited) => deposited,
        Err(refusal) => {
            return Sent {
                refusals: vec![refusal],
                ..Sent::default()
            };
        }
    };
    let mut sent = Sent::default();
    for account in &sending.accounts {
        let assets = assets(account, sending.request.kind, &deposited);
        match post(&connectors, &sending, account, &assets).await {
            Ok(id) => {
                sent.created += 1;
                if !id.is_empty() {
                    sent.posts.push(id);
                }
            }
            Err(refusal) => sent.refusals.push(format!("{} : {refusal}", account.name)),
        }
    }
    sent
}

/// Le post de `account`, par son connecteur ; ce qui le refuse.
async fn post(
    connectors: &Connectors,
    sending: &Sending,
    account: &Account,
    assets: &[Asset],
) -> Result<String, String> {
    let plugged = connectors
        .get(&account.connector)
        .ok_or("son connecteur n'est plus branché")?;
    let card = &plugged.card;
    let key = sending.keys.of(&card.id).get(account.key);
    let key = key.ok_or_else(|| format!("sa clé {} a été retirée", card.name))?;
    let needed = if sending.request.when.is_some() {
        Capability::Schedule
    } else {
        Capability::Publish
    };
    if let Some(why) = card.lack(needed) {
        return Err(why);
    }
    let draft = Draft {
        account,
        request: &sending.request,
        assets,
    };
    let posted = plugged.connector.publish(key, draft).await;
    posted.map_err(|error: ConnectorError| error.to_string())
}

/// Les fichiers de `sending` déposés sur le site ; aucun si tous ses
/// comptes passent par un connecteur qui les envoie lui-même (SV-497).
async fn deposit(
    connectors: &Connectors,
    uploader: &dyn Uploader,
    sending: &Sending,
) -> Result<Vec<(Media, Links)>, String> {
    let linked = sending.accounts.iter().any(|account| {
        let plugged = connectors.get(&account.connector);
        plugged.is_none_or(|plugged| !plugged.card.reads_files)
    });
    let mut deposited = Vec::new();
    if linked {
        for file in &sending.request.files {
            deposited.push(upload(uploader, &sending.site, file).await?);
        }
    }
    Ok(deposited)
}

/// Dépose `file`, ou dit pourquoi il n'est pas arrivé.
async fn upload(
    uploader: &dyn Uploader,
    site: &SiteConfig,
    file: &Path,
) -> Result<(Media, Links), String> {
    let name = file
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let media = media_of(file).ok_or_else(|| format!("{name} : ni image ni vidéo"))?;
    let links = uploader
        .upload(site, file)
        .await
        .map_err(|error| format!("{name} : {error}"))?;
    Ok((media, links))
}

/// Les liens que Buffer lira pour `account` : Instagram ne prend que du
/// JPEG, et son fil qu'entre 4:5 et 1.91:1 ; ailleurs, le fichier tel
/// quel.
fn assets(account: &Account, kind: Kind, uploaded: &[(Media, Links)]) -> Vec<Asset> {
    uploaded
        .iter()
        .map(|(media, links)| {
            let instagram_image = account.network == "instagram" && *media == Media::Image;
            let url = match kind {
                Kind::Post | Kind::Carousel if instagram_image => &links.feed,
                _ if instagram_image => &links.jpeg,
                _ => &links.raw,
            };
            (*media, url.clone())
        })
        .collect()
}
