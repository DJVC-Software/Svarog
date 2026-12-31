//! Ce que Diffusion lit d'Upload-Post : les comptes de chaque profil
//! (`GET /api/uploadposts/users`), et la file : les envois programmés
//! (`GET /api/uploadposts/schedule`), ceux en cours et les derniers partis
//! (`GET /api/uploadposts/history`).

use serde_json::Value;
use svarog_platform::secret::SecretString;

use super::api::Api;
use super::wire::{History, Job, Profile, Profiles, Row, Schedule};
use crate::buffer::Account;
use crate::buffer::paris::parse;
use crate::connector::Fault;
use crate::publish::Queued;
use crate::web::Ask;

/// L'identifiant du connecteur, qui préfixe ses comptes.
pub(super) const UPLOAD_POST: &str = "uploadpost";
/// Les dernières lignes de l'historique que la file montre.
const RECENT: &str = "50";

/// Le réseau de Diffusion qu'Upload-Post nomme `platform`, et l'inverse :
/// X y est `x`, Google Business `google_business`.
pub(super) fn network(platform: &str, back: bool) -> String {
    let pairs = [("x", "twitter"), ("google_business", "googlebusiness")];
    let found = pairs.iter().find(|(theirs, ours)| {
        if back {
            *ours == platform
        } else {
            *theirs == platform
        }
    });
    found
        .map_or(platform, |(theirs, ours)| if back { theirs } else { ours })
        .to_owned()
}

/// L'identifiant Diffusion du compte `platform` du profil `profile`.
pub(super) fn ours(profile: &str, platform: &str) -> String {
    format!("{UPLOAD_POST}:{profile}:{platform}")
}

/// Le profil et le réseau Upload-Post d'un compte de Diffusion.
pub(super) fn theirs(account: &Account) -> (&str, String) {
    let rest = account
        .id
        .strip_prefix(UPLOAD_POST)
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(&account.id);
    let profile = rest.rsplit_once(':').map_or(rest, |(profile, _)| profile);
    (profile, network(&account.network, true))
}

/// Le compte de Diffusion qu'est le compte `platform` de `profile`, s'il
/// est relié.
fn account(profile: &Profile, platform: &str, social: &Value) -> Option<Account> {
    let field = |name: &str| social[name].as_str().unwrap_or_default().to_owned();
    social.as_object()?;
    let handle = field("handle");
    let name = [field("display_name"), handle.clone(), field("username")]
        .into_iter()
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| profile.username.clone());
    Some(Account {
        id: ours(&profile.username, platform),
        name,
        network: network(platform, false),
        disconnected: social["reauth_required"].as_bool().unwrap_or(false),
        handle,
        avatar: field("social_images"),
        ..Account::default()
    })
}

/// Les comptes reliés de tous les profils de la clé.
pub(super) async fn accounts(api: &Api, key: &SecretString) -> Result<Vec<Account>, Fault> {
    let read: Profiles = api.call(key, Ask::get("/api/uploadposts/users")).await?;
    let mut accounts = Vec::new();
    for profile in &read.profiles {
        for (platform, social) in &profile.social_accounts {
            accounts.extend(account(profile, platform, social));
        }
    }
    Ok(accounts)
}

/// La file : les envois programmés, puis ceux en cours et les derniers
/// partis, sur les comptes connus.
pub(super) async fn queue(
    api: &Api,
    key: &SecretString,
    known: &[Account],
) -> Result<Vec<Queued>, Fault> {
    let schedule: Schedule = api.call(key, Ask::get("/api/uploadposts/schedule")).await?;
    let mut ask = Ask::get("/api/uploadposts/history");
    ask.query.push(("limit", RECENT.to_owned()));
    let history: History = api.call(key, ask).await?;
    let mut queue: Vec<Queued> = schedule.scheduled_posts.iter().flat_map(planned).collect();
    queue.extend(history.in_progress.iter().map(|row| line(row, "sending")));
    queue.extend(history.history.iter().map(|row| {
        let status = if row.success { "sent" } else { "error" };
        line(row, status)
    }));
    queue.retain(|queued| known.iter().any(|account| account.id == queued.channel));
    Ok(queue)
}

/// Un envoi programmé, une ligne par réseau.
fn planned(job: &Job) -> Vec<Queued> {
    job.platforms
        .iter()
        .map(|platform| Queued {
            id: job.id.clone(),
            channel: ours(&job.profile_username, platform),
            status: "scheduled".to_owned(),
            text: job.title.clone(),
            link: String::new(),
            reason: String::new(),
            at: parse(&job.scheduled_date),
            key: 0,
            connector: String::new(),
        })
        .collect()
}

/// Une ligne de l'historique, dans l'état `status`.
fn line(row: &Row, status: &str) -> Queued {
    let link = row.post_url.clone().filter(|url| url.starts_with("http"));
    Queued {
        id: row
            .job_id
            .clone()
            .or_else(|| row.request_id.clone())
            .unwrap_or_default(),
        channel: ours(&row.profile_username, &row.platform),
        status: status.to_owned(),
        text: row.post_title.clone().unwrap_or_default(),
        link: link.unwrap_or_default(),
        reason: row.error_message.clone().unwrap_or_default(),
        at: parse(&row.upload_timestamp),
        key: 0,
        connector: String::new(),
    }
}
