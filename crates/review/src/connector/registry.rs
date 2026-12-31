//! Les connecteurs reliés à Diffusion (SV-495), dans l'ordre où le
//! binaire les branche : Buffer d'abord. Chacun avec sa fiche, lue une
//! fois au branchement : la fenêtre la relit à chaque image. Ceux des
//! extensions se débranchent et se rebranchent à Recharger (SV-507).

use std::fmt;
use std::sync::Arc;

use super::card::Card;
use super::port::Connector;

/// Un connecteur et sa fiche.
#[derive(Clone)]
pub(crate) struct Plugged {
    pub card: Card,
    pub connector: Arc<dyn Connector>,
}

/// Les connecteurs.
#[derive(Clone, Default)]
pub(crate) struct Connectors(Vec<Plugged>);

impl fmt::Debug for Connectors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids = self.0.iter().map(|plugged| plugged.card.id.as_str());
        f.debug_list().entries(ids).finish()
    }
}

impl Connectors {
    /// Ajoute `connector` ; un connecteur de même identifiant prend la
    /// place de l'ancien.
    pub(crate) fn plug(&mut self, connector: Arc<dyn Connector>) {
        let card = connector.card();
        self.0.retain(|plugged| plugged.card.id != card.id);
        self.0.push(Plugged { card, connector });
    }

    /// Débranche les connecteurs dont `gone` dit vrai de l'identifiant.
    pub(crate) fn unplug(&mut self, gone: impl Fn(&str) -> bool) {
        self.0.retain(|plugged| !gone(&plugged.card.id));
    }

    /// Le connecteur `id`, s'il est branché.
    pub(crate) fn get(&self, id: &str) -> Option<&Plugged> {
        self.0.iter().find(|plugged| plugged.card.id == id)
    }

    /// Les connecteurs, dans leur ordre.
    pub(crate) fn all(&self) -> &[Plugged] {
        &self.0
    }
}
