//! La clé d'un compte Mastodon : le jeton d'accès que l'utilisateur crée
//! dans les réglages de son instance (Préférences › Développement), et
//! l'adresse de cette instance, en une ligne, `jeton@instance`. Le jeton
//! est un jeton d'application, jamais le mot de passe du compte.

use svarog_platform::secret::SecretString;

use crate::connector::Fault;
use crate::web::plain;

/// Une clé lue : l'adresse de l'instance, sans `/` final, et le jeton.
#[derive(Debug)]
pub(super) struct Login {
    pub base: String,
    pub token: SecretString,
}

/// Ce que dit une clé mal écrite.
const SHAPE: &str = "la clé Mastodon s'écrit jeton@instance, par exemple AbC…@mastodon.social";

/// La clé `key` lue ; ce qui la refuse. Une instance sans schéma est en
/// https ; le clair n'est admis que vers le poste lui-même.
pub(super) fn login(key: &SecretString) -> Result<Login, Fault> {
    let (token, instance) = key
        .expose_secret()
        .rsplit_once('@')
        .ok_or_else(|| Fault::Refused(SHAPE.into()))?;
    let instance = instance.trim_end_matches('/');
    if token.is_empty() || instance.is_empty() {
        return Err(Fault::Refused(SHAPE.into()));
    }
    let base = if instance.starts_with("https://") || plain(instance) {
        instance.to_owned()
    } else if instance.contains("://") {
        return Err(Fault::Refused(
            "l'instance Mastodon se joint en https".into(),
        ));
    } else {
        format!("https://{instance}")
    };
    Ok(Login {
        base,
        token: SecretString::new(token),
    })
}

/// Le nom de l'instance, sans schéma : `mastodon.social`.
pub(super) fn host(base: &str) -> &str {
    base.split_once("://").map_or(base, |(_, host)| host)
}

#[cfg(test)]
mod tests {
    use super::{host, login};
    use crate::connector::Fault;
    use svarog_platform::secret::SecretString;

    #[test]
    fn a_bare_instance_is_reached_in_https() {
        let read = login(&SecretString::new("tok@mastodon.social/"));
        let base = read.map(|login| login.base);
        assert_eq!(base.ok().as_deref(), Some("https://mastodon.social"));
    }

    #[test]
    fn a_key_without_instance_says_how_it_is_written() {
        let read = login(&SecretString::new("tok"));
        assert!(matches!(read, Err(Fault::Refused(why)) if why.contains("jeton@instance")));
    }

    #[test]
    fn a_token_never_leaves_in_clear_for_another_machine() {
        let read = login(&SecretString::new("tok@http://mastodon.social"));
        assert!(matches!(read, Err(Fault::Refused(_))));
        let local = login(&SecretString::new("tok@http://127.0.0.1:8080"));
        assert_eq!(
            local.map(|login| login.base).ok().as_deref(),
            Some("http://127.0.0.1:8080")
        );
    }

    #[test]
    fn the_host_of_an_instance_has_no_scheme() {
        assert_eq!(host("https://piaille.fr"), "piaille.fr");
    }
}
