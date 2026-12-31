//! Ce qui empêche un fournisseur de répondre, dit en clair pour la carte
//! ou le fil qui l'a demandé.
//!
//! **Aucune variante ne porte la clé.** Un refus 401 ne garde même pas le
//! message du service : `OpenAI` y recopie le début et la fin de la clé
//! (« Incorrect API key provided: sk-ab…yz »). Les autres messages passent
//! par [`scrub`], qui masque tout mot assez long pour être un secret.

/// Ce qui empêche un fournisseur de répondre.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    /// HTTP 401 : la clé est fausse, révoquée ou expirée.
    #[error("le service refuse cette clé : la recoller, ou en créer une autre")]
    KeyRefused,
    /// Le crédit, l'abonnement ou la limite de dépense est épuisé.
    #[error("quota atteint : crédit ou abonnement épuisé")]
    Quota,
    /// HTTP 429 sans mot de quota : trop de requêtes à la fois.
    #[error("trop de requêtes, réessayer dans un moment")]
    Throttled,
    /// Le réseau, le DNS ou le délai : aucune réponse.
    #[error("injoignable (réseau, nom ou délai) : {0}")]
    Unreachable(String),
    /// HTTP 5xx, ou 529 chez Anthropic.
    #[error("service en panne (HTTP {0})")]
    Down(u16),
    /// Un autre refus, avec ce que le service en dit.
    #[error("refusé (HTTP {status}) : {said}")]
    Refused {
        /// Le statut HTTP ; 0 pour un outil MCP.
        status: u16,
        /// Ce que le service en dit, masqué.
        said: String,
    },
    /// Une réponse qui n'a pas la forme attendue.
    #[error("réponse illisible : {0}")]
    Unreadable(String),
    /// Ce fournisseur ne sait pas faire cette sorte-là.
    #[error("ce fournisseur ne sait pas faire cela")]
    Unsupported,
    /// La demande manque d'un réglage que le fournisseur exige.
    #[error("{0}")]
    Incomplete(String),
    /// Le fournisseur ne prend pas de son d'exemple (SV-472).
    #[error("ce fournisseur ne prend pas de son d'exemple")]
    NoExample,
    /// Le programme local n'est pas installé.
    #[error("non installé : {0}")]
    Missing(String),
    /// Le trousseau du système ne répond pas, ou n'existe pas.
    #[error("trousseau : {0}")]
    Keyring(String),
    /// Aucune clé gardée pour ce fournisseur.
    #[error("aucune clé gardée : brancher le fournisseur d'abord")]
    NoKey,
    /// Hors de la fenêtre (SV-472) : ce compte n'est pas branché dans
    /// Réglages › Fournisseurs.
    #[error("fournisseur non branché : le brancher dans Réglages › Fournisseurs de la fenêtre")]
    Unplugged,
    /// Hors de la fenêtre (SV-472) : le premier envoi vers ce compte n'a
    /// jamais été confirmé dans la fenêtre.
    #[error("premier envoi jamais confirmé : l'essayer une fois depuis la fenêtre")]
    Unconfirmed,
    /// L'utilisateur n'a pas confirmé l'envoi.
    #[error("envoi annulé")]
    Declined,
}

/// Un mot plus long que celui-ci se masque : aucun message utile d'un
/// service n'en a, une clé en a toujours.
const LONGEST_WORD: usize = 20;

/// `said`, sans `key` ni aucun mot qui pourrait en être un, et borné.
#[must_use]
pub(crate) fn scrub(said: &str, key: &str) -> String {
    let said = if key.is_empty() {
        said.to_owned()
    } else {
        said.replace(key, "[masqué]")
    };
    let words: Vec<&str> = said
        .split_whitespace()
        .map(|word| {
            if word.chars().count() > LONGEST_WORD && !word.contains("://") {
                "[masqué]"
            } else {
                word
            }
        })
        .collect();
    let joined = words.join(" ");
    joined.chars().take(300).collect()
}
