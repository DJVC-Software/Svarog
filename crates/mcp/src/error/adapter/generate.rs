//! Les refus de `media_import {generate}` (SV-472) : la génération d'un
//! son par un fournisseur branché dans la fenêtre.

/// Un serveur qui n'a rien pour générer : le binaire ne l'a pas câblé.
pub(crate) const NO_GENERATOR: &str = "no_generator";

/// Un fournisseur que la fenêtre n'a pas branché (Réglages ›
/// Fournisseurs) ; `details.provider` le nomme.
pub(crate) const PROVIDER_UNPLUGGED: &str = "provider_unplugged";

/// Un fournisseur branché vers qui aucun premier envoi n'a été confirmé
/// dans la fenêtre : la confirmation est le geste de l'utilisateur, que
/// l'agent ne donne pas à sa place.
pub(crate) const PROVIDER_UNCONFIRMED: &str = "provider_unconfirmed";

/// Un son d'exemple que le fournisseur ne prend pas.
pub(crate) const EXAMPLE_UNSUPPORTED: &str = "example_unsupported";

/// Le fournisseur a refusé, ou n'a pas répondu, ou rendu autre chose
/// qu'un son ; le message dit ce qu'il en dit, sans clé.
pub(crate) const GENERATION_FAILED: &str = "generation_failed";
