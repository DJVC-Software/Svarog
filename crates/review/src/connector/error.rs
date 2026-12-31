//! Ce qui empêche un connecteur de répondre (SV-495), typé pour que la
//! fenêtre dise l'état d'un connecteur (clé refusée, quota) sans lire un
//! message. Aucune variante ne porte la clé : le message se montre dans
//! l'onglet. Les messages nomment le service, comme Buffer les disait.

use std::fmt;

use super::card::Capability;

/// Ce qui a manqué.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// La clé est fausse, révoquée ou expirée (HTTP 401).
    KeyRefused,
    /// Le quota de la clé est atteint (HTTP 429).
    Throttled,
    /// Le réseau, le DNS ou le délai : aucune réponse.
    Unreachable(String),
    /// Le connecteur ne sait pas faire ce qu'on lui demande.
    Unsupported(Capability),
    /// Le service est en panne (HTTP 5xx).
    Down(u16),
    /// Un autre statut d'échec.
    Status(u16),
    /// Une réponse trop longue, ou qui n'a pas la forme attendue.
    Unreadable(String),
    /// Le service refuse la requête, et dit pourquoi.
    Refused(String),
}

/// Un échec de `service`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) struct ConnectorError {
    /// Le nom d'usage du service : `Buffer`.
    pub service: String,
    pub fault: Fault,
}

impl ConnectorError {
    /// `fault`, chez `service`.
    pub(crate) fn new(service: impl Into<String>, fault: Fault) -> Self {
        Self {
            service: service.into(),
            fault,
        }
    }
}

impl fmt::Display for ConnectorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let service = &self.service;
        match &self.fault {
            Fault::KeyRefused => write!(f, "clé refusée par {service}"),
            Fault::Throttled => write!(f, "{service} limite les requêtes, réessayer plus tard"),
            Fault::Unreachable(why) => write!(f, "{service} injoignable : {why}"),
            Fault::Unsupported(capability) => {
                write!(f, "{service} ne sait pas {}", capability.verb())
            }
            Fault::Down(code) => write!(f, "{service} en panne (HTTP {code})"),
            Fault::Status(code) => write!(f, "{service} répond HTTP {code}"),
            Fault::Unreadable(why) => write!(f, "réponse de {service} illisible : {why}"),
            Fault::Refused(why) => write!(f, "{service} refuse la requête : {why}"),
        }
    }
}
