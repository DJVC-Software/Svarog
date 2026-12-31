//! Le port d'un service de publication (SV-495) : ce que Diffusion
//! demande à Buffer, à un autre service (SV-496), à un réseau ouvert
//! (SV-497) ou à une extension (SV-498). Le trait est ici, chez celui qui
//! le consomme ; chaque adaptateur l'implémente, et les épreuves le
//! remplacent par le connecteur d'épreuve, sans réseau.
//!
//! Seuls [`Connector::card`] et [`Connector::roster`] sont exigés : ce
//! qu'un connecteur ne sait pas faire rend [`Fault::Unsupported`], et sa
//! fiche dit pourquoi. Diffusion ne l'appelle pas pour ce que sa fiche ne
//! déclare pas.

use std::future::Future;
use std::pin::Pin;

use svarog_platform::secret::SecretString;

use super::card::{Capability, Card};
use super::error::{ConnectorError, Fault};
use crate::buffer::{Account, Post};
use crate::publish::{Asset, Queued, Request};

/// Ce qu'un appel rend, un jour.
pub(crate) type Call<'a, T> = Pin<Box<dyn Future<Output = Result<T, ConnectorError>> + Send + 'a>>;

/// Ce qu'une clé relie.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Roster {
    /// Le compte du service qui porte la clé (son adresse), s'il le dit.
    pub owner: Option<String>,
    /// Les comptes de réseau : `connector`, `key` et `pack` y sont posés
    /// par Diffusion, le connecteur peut les laisser vides.
    pub accounts: Vec<Account>,
    /// Ce que le connecteur se rappelle pour les appels qui suivent (les
    /// organisations de Buffer) ; Diffusion n'y lit rien.
    pub scopes: Vec<String>,
}

/// Un post à publier sur un compte : le texte, le média déjà déposé à
/// une adresse publique, et le créneau.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Draft<'a> {
    pub account: &'a Account,
    /// La saisie : texte, nature, créneau (`when`, absent pour tout de
    /// suite), déclaration d'IA.
    pub request: &'a Request,
    /// Les fichiers, dans l'ordre : leur nature et leur lien.
    pub assets: &'a [Asset],
}

/// Les chiffres d'un compte.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Audience {
    pub followers: f64,
}

/// Ce qui ouvre une page dans le navigateur de l'utilisateur.
pub(crate) type Opener = Box<dyn FnOnce(String) + Send>;

/// Un service de publication.
pub(crate) trait Connector: Send + Sync + 'static {
    /// Sa fiche : nom, logo, page de clé, capacités.
    fn card(&self) -> Card;

    /// Les comptes que `key` relie.
    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster>;

    /// Les posts publiés depuis `since` (secondes Unix), avec leurs
    /// chiffres, du plus récent au plus ancien.
    fn harvest<'a>(
        &'a self,
        _key: &'a SecretString,
        _roster: &'a Roster,
        _since: i64,
    ) -> Call<'a, Vec<Post>> {
        unsupported(self.card().name, Capability::PostFigures)
    }

    /// Les derniers posts, quel que soit leur état.
    fn queue<'a>(&'a self, _key: &'a SecretString, _roster: &'a Roster) -> Call<'a, Vec<Queued>> {
        unsupported(self.card().name, Capability::Status)
    }

    /// Publie ou programme `draft` ; rend l'identifiant du post, vide si
    /// le service n'en dit pas.
    fn publish<'a>(&'a self, _key: &'a SecretString, _draft: Draft<'a>) -> Call<'a, String> {
        unsupported(self.card().name, Capability::Publish)
    }

    /// Supprime le post `id`.
    fn delete<'a>(&'a self, _key: &'a SecretString, _id: &'a str) -> Call<'a, ()> {
        unsupported(self.card().name, Capability::Delete)
    }

    /// Les chiffres de `account`.
    fn audience<'a>(&'a self, _key: &'a SecretString, _account: &'a Account) -> Call<'a, Audience> {
        unsupported(self.card().name, Capability::AccountFigures)
    }

    /// La clé qu'un consentement dans le navigateur donne (SV-497) :
    /// `client` est ce que l'utilisateur a collé, `open` montre la page
    /// où il consent. Seul un connecteur dont la fiche dit `consent` est
    /// appelé.
    fn authorize<'a>(&'a self, _client: &'a SecretString, _open: Opener) -> Call<'a, SecretString> {
        let service = self.card().name;
        Box::pin(async move {
            let why = "sa clé se colle, sans passer par le navigateur".to_owned();
            Err(ConnectorError::new(service, Fault::Refused(why)))
        })
    }
}

/// Le refus de ce que `service` ne sait pas faire.
fn unsupported<'a, T: Send + 'a>(service: String, capability: Capability) -> Call<'a, T> {
    Box::pin(async move { Err(ConnectorError::new(service, Fault::Unsupported(capability))) })
}
