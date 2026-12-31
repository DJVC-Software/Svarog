//! Le connecteur d'épreuve : un service en mémoire qui sait tout faire
//! (sauf ce qu'on lui retire), et note chaque appel. Ses clés disent ce
//! qu'il répond : `refusee` est refusée, `quota` a épuisé le sien,
//! `coupee` ne joint rien ; toute autre clé voit le monde de l'épreuve.

use std::sync::{Arc, Mutex, PoisonError};

use svarog_platform::secret::SecretString;

use crate::buffer::{Account, Post};
use crate::connector::{
    Audience, Call, Capability, Card, Connector, ConnectorError, Draft, Fault, Roster,
};
use crate::publish::Queued;

/// L'identifiant du connecteur d'épreuve.
pub(crate) const PROOF: &str = "epreuve";

/// Ce que le faux service porte, et ce qu'on lui a demandé.
#[derive(Clone, Debug, Default)]
pub(crate) struct World {
    pub accounts: Vec<Account>,
    pub posts: Vec<Post>,
    pub queue: Vec<Queued>,
    pub followers: f64,
    /// Chaque appel, par son nom : `roster`, `harvest`, `publish`…
    pub calls: Vec<String>,
    /// Chaque post publié : la clé, le compte, le texte, le créneau.
    pub published: Vec<(String, String, String, Option<i64>)>,
    pub deleted: Vec<String>,
}

/// Le connecteur d'épreuve, son monde partagé avec l'épreuve.
#[derive(Clone, Default)]
pub(crate) struct Proof {
    pub world: Arc<Mutex<World>>,
    /// Ce qu'on lui retire, et pourquoi.
    pub lacks: Vec<(Capability, String)>,
    /// Vrai s'il envoie lui-même les fichiers du poste (SV-497).
    pub reads: bool,
}

impl Proof {
    /// Un connecteur qui porte `world`.
    pub(crate) fn new(world: World) -> Self {
        Self {
            world: Arc::new(Mutex::new(world)),
            lacks: Vec::new(),
            reads: false,
        }
    }

    /// Le monde, tel qu'il est maintenant.
    pub(crate) fn seen(&self) -> World {
        self.world
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Note l'appel `call` avec `key`, et dit ce que la clé en répond.
    fn answer(&self, call: &str, key: &SecretString) -> Result<World, ConnectorError> {
        let mut world = self.world.lock().unwrap_or_else(PoisonError::into_inner);
        world.calls.push(call.to_owned());
        let fault = match key.expose_secret() {
            "refusee" => Some(Fault::KeyRefused),
            "quota" => Some(Fault::Throttled),
            "coupee" => Some(Fault::Unreachable("délai dépassé".into())),
            _ => None,
        };
        match fault {
            Some(fault) => Err(ConnectorError::new("Épreuve", fault)),
            None => Ok(world.clone()),
        }
    }

    fn change(&self, change: impl FnOnce(&mut World)) {
        change(&mut self.world.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

impl Connector for Proof {
    fn card(&self) -> Card {
        let lacked =
            |capability: &Capability| self.lacks.iter().any(|(gone, _)| gone == capability);
        Card {
            id: PROOF.to_owned(),
            name: "Épreuve".to_owned(),
            glyph: ('É', [200, 120, 220]),
            key_page: "https://epreuve.test/cles".to_owned(),
            can: Capability::ALL.into_iter().filter(|c| !lacked(c)).collect(),
            why: self.lacks.clone(),
            reads_files: self.reads,
            ..Card::default()
        }
    }

    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async move {
            let world = self.answer("roster", key)?;
            Ok(Roster {
                owner: Some(format!("{}@epreuve.test", key.expose_secret())),
                accounts: world.accounts,
                scopes: Vec::new(),
            })
        })
    }

    fn harvest<'a>(
        &'a self,
        key: &'a SecretString,
        _: &'a Roster,
        since: i64,
    ) -> Call<'a, Vec<Post>> {
        Box::pin(async move {
            let world = self.answer("harvest", key)?;
            Ok(world
                .posts
                .into_iter()
                .filter(|post| post.at >= since)
                .collect())
        })
    }

    fn queue<'a>(&'a self, key: &'a SecretString, _: &'a Roster) -> Call<'a, Vec<Queued>> {
        Box::pin(async move { Ok(self.answer("queue", key)?.queue) })
    }

    fn publish<'a>(&'a self, key: &'a SecretString, draft: Draft<'a>) -> Call<'a, String> {
        Box::pin(async move {
            self.answer("publish", key)?;
            let request = draft.request;
            let noted = (
                key.expose_secret().to_owned(),
                draft.account.id.clone(),
                request.caption.clone(),
                request.when,
            );
            self.change(|world| world.published.push(noted));
            Ok(format!("epreuve-{}", draft.account.id))
        })
    }

    fn delete<'a>(&'a self, key: &'a SecretString, id: &'a str) -> Call<'a, ()> {
        Box::pin(async move {
            self.answer("delete", key)?;
            self.change(|world| world.deleted.push(id.to_owned()));
            Ok(())
        })
    }

    fn audience<'a>(&'a self, key: &'a SecretString, _: &'a Account) -> Call<'a, Audience> {
        Box::pin(async move {
            let world = self.answer("audience", key)?;
            Ok(Audience {
                followers: world.followers,
            })
        })
    }
}

/// Un compte du connecteur d'épreuve, `handle` sur `network`.
pub(crate) fn account(id: &str, handle: &str, network: &str) -> Account {
    Account {
        id: id.into(),
        name: handle.into(),
        handle: handle.into(),
        network: network.into(),
        ..Account::default()
    }
}
