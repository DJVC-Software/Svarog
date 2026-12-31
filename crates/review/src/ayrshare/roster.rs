//! Les comptes qu'une clé Ayrshare relie (`GET /user`) : `accounts` donne
//! chaque compte et son `linkedAccountId`, que la publication renvoie pour
//! nommer le compte quand un réseau en a plusieurs ; `displayNames` donne
//! le nom d'usage, l'identifiant sur le réseau et l'avatar. Un profil
//! d'avant les comptes multiples n'a que `displayNames`.

use serde_json::Value;
use svarog_platform::secret::SecretString;

use super::api::Api;
use crate::buffer::Account;
use crate::connector::Fault;
use crate::web::Ask;

/// L'identifiant du connecteur, qui préfixe ses comptes.
pub(super) const AYRSHARE: &str = "ayrshare";

/// Le réseau de Diffusion qu'Ayrshare nomme `platform`, et l'inverse :
/// Google Business y est `gmb`.
pub(super) fn network(platform: &str, back: bool) -> String {
    match (platform, back) {
        ("gmb", false) => "googlebusiness".to_owned(),
        ("googlebusiness", true) => "gmb".to_owned(),
        _ => platform.to_owned(),
    }
}

/// Le réseau Ayrshare et le `linkedAccountId` d'un compte de Diffusion,
/// s'il en a un.
pub(super) fn theirs(account: &Account) -> (String, Option<&str>) {
    let rest = account
        .id
        .strip_prefix(AYRSHARE)
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(&account.id);
    let linked = rest.split_once(':').map(|(_, linked)| linked);
    (network(&account.network, true), linked)
}

/// L'entrée de `displayNames` du réseau `platform`, celle de l'identifiant
/// `external` s'il est dit.
fn shown<'a>(user: &'a Value, platform: &str, external: Option<&str>) -> Option<&'a Value> {
    let names = user["displayNames"].as_array()?;
    names.iter().find(|name| {
        name["platform"] == platform && external.is_none_or(|external| name["id"] == external)
    })
}

/// Le compte de Diffusion du réseau `platform`, de `linked` s'il est dit.
fn account(user: &Value, platform: &str, entry: Option<&Value>) -> Account {
    let field = |value: Option<&Value>, name: &str| {
        value
            .and_then(|value| value[name].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let linked = field(entry, "linkedAccountId");
    let external = entry.and_then(|entry| entry["externalId"].as_str());
    // Le nom d'un autre compte du même réseau ne vaut pas pour celui-ci.
    // Le nom d'un autre compte du même réseau ne vaut pas pour celui-ci.
    let shown = shown(user, platform, external);
    let handle = field(shown, "username");
    let name = [
        field(shown, "displayName"),
        field(entry, "displayName"),
        handle.clone(),
    ]
    .into_iter()
    .find(|name| !name.is_empty())
    .unwrap_or_else(|| platform.to_owned());
    let id = if linked.is_empty() {
        format!("{AYRSHARE}:{platform}")
    } else {
        format!("{AYRSHARE}:{platform}:{linked}")
    };
    Account {
        id,
        name,
        network: network(platform, false),
        handle,
        avatar: field(shown, "userImage"),
        ..Account::default()
    }
}

/// Les comptes reliés, et l'adresse du compte Ayrshare s'il la dit.
pub(super) async fn accounts(
    api: &Api,
    key: &SecretString,
) -> Result<(Vec<Account>, Option<String>), Fault> {
    let user: Value = api.call(key, Ask::get("/user")).await?;
    let owner = user["email"].as_str().map(str::to_owned);
    let linked = user["accounts"]
        .as_array()
        .filter(|linked| !linked.is_empty());
    let accounts = match linked {
        Some(linked) => linked
            .iter()
            .filter_map(|entry| Some(account(&user, entry["platform"].as_str()?, Some(entry))))
            .collect(),
        None => user["activeSocialAccounts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|platform| account(&user, platform, None))
            .collect(),
    };
    Ok((accounts, owner))
}
