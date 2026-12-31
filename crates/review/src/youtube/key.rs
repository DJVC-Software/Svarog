//! La clé d'un compte `YouTube` : l'identifiant client OAuth que
//! l'utilisateur crée dans sa console Google Cloud (type « Application de
//! bureau »), son secret, et le jeton de rafraîchissement que son
//! consentement a donné, en une ligne : `client:secret:jeton`. Google
//! ne traite pas le secret d'une application de bureau comme un secret,
//! mais la ligne entière va au trousseau. Jamais de mot de passe.

use svarog_platform::secret::SecretString;

use crate::connector::Fault;

/// Un client OAuth : l'identifiant, et son secret, vide s'il n'en a pas.
#[derive(Debug, Clone)]
pub(super) struct Client {
    pub id: String,
    pub secret: SecretString,
}

/// Ce que dit un identifiant mal collé.
const SHAPE: &str = "colle l'identifiant client, puis « : » et son secret";

/// Le client que l'utilisateur a collé : `identifiant` ou
/// `identifiant:secret`.
pub(super) fn client(pasted: &SecretString) -> Result<Client, Fault> {
    let pasted = pasted.expose_secret().trim();
    let (id, secret) = pasted.split_once(':').unwrap_or((pasted, ""));
    if !id.ends_with(".apps.googleusercontent.com") || secret.contains(':') {
        return Err(Fault::Refused(SHAPE.into()));
    }
    Ok(Client {
        id: id.to_owned(),
        secret: SecretString::new(secret),
    })
}

/// La clé gardée : le client et son jeton de rafraîchissement.
pub(super) fn grant(key: &SecretString) -> Result<(Client, SecretString), Fault> {
    let (pasted, refresh) = key
        .expose_secret()
        .rsplit_once(':')
        .ok_or_else(|| Fault::Refused("clé YouTube incomplète : reconnecte-toi".into()))?;
    let client = client(&SecretString::new(pasted))?;
    Ok((client, SecretString::new(refresh)))
}

/// La ligne que le trousseau garde pour `client` et `refresh`.
pub(super) fn line(client: &Client, refresh: &str) -> SecretString {
    let secret = client.secret.expose_secret();
    SecretString::new(format!("{}:{secret}:{refresh}", client.id))
}

#[cfg(test)]
mod tests {
    use super::{client, grant, line};
    use svarog_platform::secret::SecretString;

    const ID: &str = "123-abc.apps.googleusercontent.com";

    #[test]
    fn a_client_without_secret_is_kept_with_an_empty_one() {
        let read = client(&SecretString::new(ID));
        assert_eq!(
            read.map(|client| client.secret.expose_secret().to_owned())
                .ok()
                .as_deref(),
            Some("")
        );
    }

    #[test]
    fn something_else_than_a_google_client_is_refused() {
        assert!(client(&SecretString::new("mon-mot-de-passe")).is_err());
    }

    #[test]
    fn the_kept_line_reads_back_its_client_and_its_token() -> Result<(), Box<dyn std::error::Error>>
    {
        let pasted = client(&SecretString::new(format!("{ID}:GOCSPX-s")))
            .map_err(|fault| format!("{fault:?}"))?;
        let kept = line(&pasted, "1//0g-jeton");
        let (back, refresh) = grant(&kept).map_err(|fault| format!("{fault:?}"))?;
        assert_eq!(
            (back.id.as_str(), back.secret.expose_secret()),
            (ID, "GOCSPX-s")
        );
        assert_eq!(refresh.expose_secret(), "1//0g-jeton");
        Ok(())
    }
}
