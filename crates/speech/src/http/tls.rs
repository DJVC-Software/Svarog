//! La pile TLS du client, assemblée ici plutôt qu'installée globalement.
//!
//! `reqwest` sans fournisseur (`rustls-no-provider`) lit le fournisseur
//! global de `rustls` ou panique : lui passer une configuration complète
//! évite l'un et l'autre — rien de global (docs/INGENIERIE.md § 2.2), et
//! le fournisseur est `ring`, pur Rust, sans OpenSSL ni aws-lc dans
//! l'arbre. Les certificats racine sont ceux de la plateforme : le magasin
//! de l'OS, auquel le poste fait déjà confiance.
//!
//! La même pile sert au transport des services distants et au
//! téléchargement des modèles (`models/download.rs`) : l'erreur reste celle
//! de `rustls`, chaque appelant la traduit vers sa variante.

use std::sync::Arc;

use rustls_platform_verifier::BuilderVerifierExt;

/// `ring`, versions sûres par défaut, vérificateur de la plateforme, sans
/// certificat client.
///
/// # Errors
///
/// Celle de `rustls` s'il refuse la configuration ou si le vérificateur de
/// la plateforme ne se charge pas.
pub(crate) fn client_config() -> Result<rustls::ClientConfig, rustls::Error> {
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()?
        .with_platform_verifier()?
        .with_no_client_auth();
    Ok(config)
}
