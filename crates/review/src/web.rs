//! Le client https des réseaux ouverts (SV-497) et des services de
//! programmation (SV-496, `rest.rs`) : Mastodon, `YouTube`, Zernio et les
//! autres y passent leurs requêtes, construites par leur adaptateur. La pile TLS
//! est celle de Buffer (`buffer/https.rs::client`) : `ring`, les racines
//! du poste, sans redirection, une réponse bornée.
//!
//! **Aucune erreur ne porte d'URL** (`reqwest::Error::without_url`) : une
//! requête peut y porter un jeton, et les messages se montrent dans
//! l'onglet.

#[cfg(test)]
pub(crate) mod fake;
mod http;
mod mime;
mod rest;

pub use http::Web;
pub(crate) use http::{Answer, plain};
pub(crate) use mime::mime_of;
pub(crate) use rest::{Ask, Rest, Scheme, judge, read};
