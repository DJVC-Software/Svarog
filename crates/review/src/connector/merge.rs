//! Un compte vu par deux connecteurs n'apparaît qu'une fois (SV-495) :
//! même réseau et même identifiant sur le réseau. Celui qui reste est vu
//! par le connecteur qui sait le plus ; à égalité, par le premier branché.
//! Les posts que l'autre en rendait sont les mêmes posts : ils ne se
//! comptent pas deux fois. Les comptes d'un même connecteur, eux, restent
//! tous, comme avant SV-495 : deux organisations Buffer peuvent relier le
//! même réseau.

use std::collections::BTreeMap;

use crate::buffer::Account;

/// Les comptes qu'une clé a rendus, et ce que son connecteur sait faire.
pub(super) struct Seen {
    pub connector: String,
    /// Le nombre de capacités de son connecteur.
    pub skill: usize,
    pub accounts: Vec<Account>,
}

/// Les comptes de toutes les clés sans doublon, et le compte qui reste à
/// la place de chaque compte écarté : `(rang dans seen, identifiant)`
/// donne l'identifiant gardé.
pub(super) fn accounts(seen: &[Seen]) -> (Vec<Account>, BTreeMap<(usize, String), String>) {
    let mut best: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
    for (rank, one) in seen.iter().enumerate() {
        for (index, account) in one.accounts.iter().enumerate() {
            let Some(identity) = identity(account) else {
                continue;
            };
            let held = best.entry(identity).or_insert((rank, index));
            if one.skill > seen[held.0].skill {
                *held = (rank, index);
            }
        }
    }
    let mut kept = Vec::new();
    let mut moved = BTreeMap::new();
    for (rank, one) in seen.iter().enumerate() {
        for account in &one.accounts {
            let winner = identity(account).and_then(|identity| best.get(&identity).copied());
            match winner {
                Some((won, at)) if seen[won].connector != one.connector => {
                    let id = seen[won].accounts[at].id.clone();
                    moved.insert((rank, account.id.clone()), id);
                }
                _ => kept.push(account.clone()),
            }
        }
    }
    (kept, moved)
}

/// Ce qui fait d'un compte le même d'un connecteur à l'autre : son réseau
/// et son identifiant, en minuscules, sans `@` ; rien sans identifiant.
fn identity(account: &Account) -> Option<(String, String)> {
    let handle = if account.handle.is_empty() {
        &account.name
    } else {
        &account.handle
    };
    let handle = handle.trim().trim_start_matches('@').to_lowercase();
    if handle.is_empty() {
        return None;
    }
    let network = account.network.trim().to_lowercase();
    // Buffer nomme X `twitter` ; un réseau ouvert le nommera `x`.
    let network = if network == "x" {
        "twitter".to_owned()
    } else {
        network
    };
    Some((network, handle))
}
