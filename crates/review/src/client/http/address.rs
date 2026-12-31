//! L'adresse du serveur partagé, jugée à la frontière : `http://`, sans
//! identifiant.
//!
//! **`https://` est refusé.** Le serveur ne porte pas de TLS (ADR 0016) :
//! une adresse en `https` ne mènerait à aucun `svarog-mcp`, et la pile TLS
//! du client n'a aucune racine pour vérifier qui répondrait (`http.rs`).
//! Hors de la boucle locale, c'est un tunnel chiffré qui transporte, sous
//! lequel le client nomme `127.0.0.1`.
//!
//! **Un identifiant dans l'adresse est refusé** (`http://nom:secret@…`) :
//! la ligne de commande se lit par tout processus du poste, et le jeton
//! passe par l'environnement.

use reqwest::Url;

/// L'adresse d'un serveur MCP en HTTP streamable, `http://hôte:port/mcp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerUrl(Url);

/// Une adresse refusée.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UrlError {
    /// Elle ne s'analyse pas.
    #[error("adresse illisible : {detail}")]
    Unreadable {
        /// Ce que l'analyse en dit.
        detail: String,
    },
    /// Un autre schéma que `http`.
    #[error("schéma {scheme} refusé, http seulement")]
    Scheme {
        /// Le schéma écrit.
        scheme: String,
    },
    /// Un nom ou un mot de passe dans l'adresse.
    #[error("identifiant dans l'adresse refusé")]
    Credentials,
}

impl ServerUrl {
    /// L'adresse écrite dans `text`.
    ///
    /// # Errors
    ///
    /// [`UrlError`] ; rien n'est complété, pas même le chemin `/mcp`.
    pub fn parse(text: &str) -> Result<Self, UrlError> {
        let url = Url::parse(text).map_err(|error| UrlError::Unreadable {
            detail: error.to_string(),
        })?;
        if url.scheme() != "http" {
            return Err(UrlError::Scheme {
                scheme: url.scheme().to_owned(),
            });
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(UrlError::Credentials);
        }
        Ok(Self(url))
    }

    /// L'adresse, telle que l'analyse l'a normalisée.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_http_address_is_kept_as_written() -> Result<(), UrlError> {
        let url = ServerUrl::parse("http://127.0.0.1:7777/mcp")?;
        assert_eq!(url.as_str(), "http://127.0.0.1:7777/mcp");
        Ok(())
    }

    /// La mutation qu'il tue : le schéma jamais regardé, et une attache en
    /// `https` qu'aucune racine ne vérifie.
    #[test]
    fn an_https_address_is_refused_by_its_scheme() {
        assert_eq!(
            ServerUrl::parse("https://127.0.0.1:7777/mcp"),
            Err(UrlError::Scheme {
                scheme: "https".to_owned()
            })
        );
    }

    /// La mutation qu'il tue : un mot de passe porté par la ligne de
    /// commande, que reqwest enverrait en `Basic` à côté du jeton.
    #[test]
    fn an_address_carrying_a_name_or_a_password_is_refused() {
        for text in [
            "http://nom@127.0.0.1:7777/mcp",
            "http://:secret@127.0.0.1:7777/mcp",
        ] {
            assert_eq!(ServerUrl::parse(text), Err(UrlError::Credentials), "{text}");
        }
    }

    /// Sans schéma, ou sans hôte : rien n'est deviné.
    #[test]
    fn an_address_that_does_not_parse_is_refused() {
        for text in ["127.0.0.1:7777/mcp", "http://"] {
            let refused = ServerUrl::parse(text);
            assert!(
                matches!(refused, Err(UrlError::Unreadable { .. })),
                "{text} : {refused:?}"
            );
        }
    }
}
