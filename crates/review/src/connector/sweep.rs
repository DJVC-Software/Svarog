//! La relève des chiffres et la lecture du bureau (SV-370, SV-372), sur
//! tous les connecteurs qui ont des clés (SV-495) : pour chaque clé, ses
//! comptes, puis ce que son connecteur sait en dire. Une clé qui échoue
//! n'empêche pas les autres, ni un connecteur les autres connecteurs : sa
//! raison rejoint ce qu'elles ont rendu. Ce que la fiche d'un connecteur
//! ne déclare pas ne lui est jamais demandé.

use svarog_platform::secret::SecretString;

use super::card::Capability;
use super::error::ConnectorError;
use super::keychain::{BUFFER, Keychain};
use super::merge::{self, Seen};
use super::port::Roster;
use super::registry::{Connectors, Plugged};
use crate::buffer::{Account, Failure, Post, Survey};
use crate::publish::{Desk, Pack, Queued};

/// Une clé et son rang, chez son connecteur.
type Ranked<'a> = (&'a Plugged, usize, &'a SecretString);

/// Les clés de `keys` que `connectors` savent servir, dans leur ordre.
fn ranked<'a>(connectors: &'a Connectors, keys: &'a Keychain) -> Vec<Ranked<'a>> {
    let mut all = Vec::new();
    for (id, set) in keys.sets() {
        // Les clés d'un connecteur débranché attendent qu'il revienne.
        if let Some(plugged) = connectors.get(id) {
            all.extend(
                set.iter()
                    .enumerate()
                    .map(|(rank, key)| (plugged, rank, key)),
            );
        }
    }
    all
}

/// La relève de `keys` : les posts publiés depuis `since`, relevés à
/// `at`, en secondes depuis l'époque Unix.
pub(crate) async fn survey(
    connectors: Connectors,
    keys: Keychain,
    (since, at): (i64, i64),
) -> Survey {
    let mut survey = Survey {
        at,
        ..Survey::default()
    };
    let mut seen = Vec::new();
    let mut posts = Vec::new();
    for (plugged, rank, key) in ranked(&connectors, &keys) {
        match crop(plugged, rank, key, since).await {
            Ok((accounts, cropped)) => {
                seen.push(Seen {
                    connector: plugged.card.id.clone(),
                    skill: plugged.card.can.len(),
                    accounts,
                });
                posts.push(cropped);
            }
            Err(error) => survey.failures.push(Failure {
                connector: plugged.card.id.clone(),
                key: rank,
                error,
            }),
        }
    }
    let (accounts, moved) = merge::accounts(&seen);
    survey.accounts = accounts;
    for (index, cropped) in posts.into_iter().enumerate() {
        let doubled = |post: &Post| moved.contains_key(&(index, post.account.clone()));
        survey
            .posts
            .extend(cropped.into_iter().filter(|post| !doubled(post)));
    }
    survey
}

/// Les comptes de la clé `key`, et les posts publiés depuis `since`.
async fn crop(
    plugged: &Plugged,
    rank: usize,
    key: &SecretString,
    since: i64,
) -> Result<(Vec<Account>, Vec<Post>), ConnectorError> {
    let (card, connector) = (&plugged.card, &plugged.connector);
    let roster = connector.roster(key).await?;
    let owner = roster.owner.clone().filter(|owner| !owner.is_empty());
    let mut accounts = stamped(plugged, &roster, (rank, owner));
    let posts = if card.can(Capability::PostFigures) {
        connector.harvest(key, &roster, since).await?
    } else {
        Vec::new()
    };
    if card.can(Capability::AccountFigures) {
        for account in &mut accounts {
            // Un compte dont les chiffres manquent garde ses posts.
            let audience = connector.audience(key, account).await;
            account.followers = audience.ok().map(|audience| audience.followers);
        }
    }
    Ok((accounts, posts))
}

/// Les comptes de `roster`, rangés sous leur connecteur, le rang de leur
/// clé et son propriétaire, ou ce rang s'il n'en dit pas.
fn stamped(
    plugged: &Plugged,
    roster: &Roster,
    (rank, owner): (usize, Option<String>),
) -> Vec<Account> {
    let pack = owner.unwrap_or_else(|| unnamed(plugged, rank));
    let mut accounts = roster.accounts.clone();
    for account in &mut accounts {
        account.connector.clone_from(&plugged.card.id);
        account.key = rank;
        account.pack.clone_from(&pack);
    }
    accounts
}

/// Le nom d'une clé dont le service ne dit pas le propriétaire.
fn unnamed(plugged: &Plugged, rank: usize) -> String {
    if plugged.card.id == BUFFER {
        format!("Clé {}", rank + 1)
    } else {
        format!("Clé {} de {}", rank + 1, plugged.card.name)
    }
}

/// Le bureau de `keys` : pour chaque clé, ses comptes et ses derniers
/// posts, du plus récent au plus ancien.
pub(crate) async fn desk(connectors: Connectors, keys: Keychain) -> Desk {
    let mut desk = Desk::default();
    let mut seen = Vec::new();
    let mut queues = Vec::new();
    for (plugged, rank, key) in ranked(&connectors, &keys) {
        let mut pack = Pack {
            connector: plugged.card.id.clone(),
            key: rank,
            name: unnamed(plugged, rank),
            error: None,
        };
        let (accounts, queue) = lineup(plugged, key, &mut pack).await;
        seen.push(Seen {
            connector: plugged.card.id.clone(),
            skill: plugged.card.can.len(),
            accounts,
        });
        queues.push(queue);
        desk.packs.push(pack);
    }
    let (accounts, moved) = merge::accounts(&seen);
    desk.accounts = accounts;
    for (index, queue) in queues.into_iter().enumerate() {
        desk.posts.extend(queue.into_iter().map(|mut post| {
            // Le post d'un compte écarté se range sous le compte gardé.
            if let Some(kept) = moved.get(&(index, post.channel.clone())) {
                post.channel.clone_from(kept);
            }
            post
        }));
    }
    desk.posts.sort_by_key(|post| std::cmp::Reverse(post.at));
    desk
}

/// Les comptes et les posts de `key`, son nom et son échec posés sur
/// `pack` ; les comptes restent si seuls les posts échouent.
async fn lineup(
    plugged: &Plugged,
    key: &SecretString,
    pack: &mut Pack,
) -> (Vec<Account>, Vec<Queued>) {
    let (card, connector) = (&plugged.card, &plugged.connector);
    let roster = match connector.roster(key).await {
        Ok(roster) => roster,
        Err(error) => {
            pack.error = Some(error.to_string());
            return (Vec::new(), Vec::new());
        }
    };
    if let Some(owner) = &roster.owner {
        pack.name.clone_from(owner);
    }
    let accounts = stamped(plugged, &roster, (pack.key, Some(pack.name.clone())));
    if !card.can(Capability::Status) {
        return (accounts, Vec::new());
    }
    match connector.queue(key, &roster).await {
        Ok(mut queue) => {
            for post in &mut queue {
                post.connector.clone_from(&card.id);
                post.key = pack.key;
            }
            (accounts, queue)
        }
        Err(error) => {
            pack.error = Some(error.to_string());
            (accounts, Vec::new())
        }
    }
}
