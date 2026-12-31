//! Où une redirection peut mener : le domaine fixé lui-même ou un de ses
//! sous-domaines, sous le même schéma que l'URL fixée, et pas plus de
//! [`MAX_REDIRECTS`] sauts. Tout le reste est arrêté avant la moindre
//! connexion, et reqwest rend l'arrêt comme cause de son erreur, d'où
//! l'hôte refusé est relu ([`foreign_host`]).

use std::error::Error as StdError;
use std::fmt;

use reqwest::redirect;

/// Sauts de redirection admis : Hugging Face en fait un, vers son CDN.
const MAX_REDIRECTS: usize = 5;

/// Une redirection hors des domaines fixés, arrêtée par la politique.
#[derive(Debug)]
struct ForeignHost(String);

impl fmt::Display for ForeignHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "redirection vers « {} » hors des domaines fixés", self.0)
    }
}

impl StdError for ForeignHost {}

/// Suit vers un domaine admis, sous `scheme`, jusqu'à [`MAX_REDIRECTS`] ;
/// arrête tout le reste avant de s'y connecter.
pub(super) fn policy(domains: &'static [&'static str], scheme: String) -> redirect::Policy {
    redirect::Policy::custom(move |attempt| {
        let next = attempt.url();
        let host = next.host_str().unwrap_or_default().to_owned();
        if next.scheme() == scheme && allowed(domains, &host) {
            redirect::Policy::limited(MAX_REDIRECTS).redirect(attempt)
        } else {
            attempt.error(ForeignHost(host))
        }
    })
}

/// L'hôte d'une redirection refusée parmi les causes de `error`, s'il y
/// en a une.
pub(super) fn foreign_host(error: &dyn StdError) -> Option<String> {
    let mut cause = error.source();
    while let Some(inner) = cause {
        if let Some(foreign) = inner.downcast_ref::<ForeignHost>() {
            return Some(foreign.0.clone());
        }
        cause = inner.source();
    }
    None
}

fn allowed(domains: &[&str], host: &str) -> bool {
    domains.iter().any(|domain| {
        host == *domain
            || host
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOMAINS: [&str; 2] = ["huggingface.co", "hf.co"];

    #[test]
    fn a_domain_admits_itself_and_its_subdomains_and_nothing_that_merely_ends_alike() {
        assert!(allowed(&DOMAINS, "huggingface.co"));
        assert!(allowed(&DOMAINS, "hf.co"));
        assert!(allowed(&DOMAINS, "us.aws.cdn.hf.co"));
        assert!(allowed(&DOMAINS, "cdn-lfs.huggingface.co"));
        assert!(!allowed(&DOMAINS, "nothf.co"));
        assert!(!allowed(&DOMAINS, "huggingface.co.example"));
        assert!(!allowed(&DOMAINS, "hf.com"));
        assert!(!allowed(&DOMAINS, ""));
    }

    /// Ce que reqwest fait de l'erreur de la politique : sa cause.
    #[derive(Debug)]
    struct Wrapped(Box<dyn StdError + Send + Sync>);

    impl fmt::Display for Wrapped {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("error following redirect")
        }
    }

    impl StdError for Wrapped {
        fn source(&self) -> Option<&(dyn StdError + 'static)> {
            Some(self.0.as_ref())
        }
    }

    #[test]
    fn a_foreign_host_is_found_behind_another_error_and_absent_otherwise() {
        let refused = Wrapped(Box::new(ForeignHost("cdn.example.invalid".to_owned())));
        assert_eq!(
            foreign_host(&refused),
            Some("cdn.example.invalid".to_owned())
        );
        let other = Wrapped(Box::new(std::io::Error::other("coupé")));
        assert_eq!(foreign_host(&other), None);
    }
}
