//! Les sons générés de `media_import {generate}` (SV-472), par les
//! fournisseurs que la fenêtre a branchés (SV-471).
//!
//! **Le serveur est un autre processus que la fenêtre** : il ne reçoit
//! d'elle ni objet ni clé. Il relit, à chaque demande, le livre des
//! fournisseurs que la fenêtre garde (`fournisseurs.json`, dans le même
//! répertoire de données, qui ne porte aucune clé), puis demande la clé du
//! compte au même trousseau, par le même `secret-tool`. Rien n'est copié :
//! ni fichier de clés, ni variable d'environnement, ni argument ; une clé
//! retirée dans la fenêtre l'est aussi pour l'agent, dès sa demande
//! suivante. Un compte jamais confirmé dans la fenêtre est refusé : le
//! premier envoi reste le geste de l'utilisateur, pas celui de l'agent.

use std::path::PathBuf;
use std::sync::Arc;

use svarog_mcp::{GenerateError, Generated, Generating, Generator, SoundKind, SoundRequest};
use svarog_platform::paths::Paths;
use svarog_review::{
    Ask, Book, Capability, Endpoints, Keyring, Known, Made, ProviderError, SecretTool, Setup,
    SoundAsk, generate, local_voice, summon,
};

/// Le nom du livre des fournisseurs, celui que la fenêtre écrit.
const BOOK: &str = "fournisseurs.json";

/// Les fournisseurs de la fenêtre, relus à chaque demande.
pub struct Wired {
    book: PathBuf,
    work: PathBuf,
    keyring: Arc<dyn Keyring>,
}

impl Wired {
    /// Les fournisseurs du livre sous `paths.data`, leurs clés au
    /// trousseau du système.
    pub fn new(paths: &Paths) -> Self {
        Self {
            book: paths.data.join(BOOK),
            work: paths.cache.join("fournisseurs"),
            keyring: Arc::new(SecretTool::new()),
        }
    }

    async fn made(&self, request: SoundRequest) -> Result<Generated, GenerateError> {
        // Absent ou illisible, le livre est vide : rien n'est branché.
        let book = Book::read(&std::fs::read(&self.book).unwrap_or_default());
        let setup = Setup {
            endpoints: Endpoints::default(),
            work: self.work.clone(),
            local: local_voice(),
        };
        let account = request.provider.clone();
        let refused = |error| refusal(error, &account);
        let keyring = Arc::clone(&self.keyring);
        let provider = summon(&account, &book, setup, keyring)
            .await
            .map_err(refused)?;
        let kind = capability(request.kind);
        let cost = cost(&account, kind, &request.prompt);
        let ask = Ask::Sound(SoundAsk {
            kind,
            prompt: request.prompt,
            voice: request.voice,
            millis: request.millis,
            reference: request.reference,
        });
        match generate(provider.as_ref(), &ask).await.map_err(refused)? {
            Made::Sound(media) => Ok(Generated {
                bytes: media.bytes,
                mime: media.mime,
                cost,
            }),
            Made::Text(_) | Made::Image(_) => Err(GenerateError::Failed(
                "le fournisseur n'a pas rendu de son".into(),
            )),
        }
    }
}

impl Generator for Wired {
    fn generate(&self, request: SoundRequest) -> Generating<'_> {
        Box::pin(self.made(request))
    }
}

const fn capability(kind: SoundKind) -> Capability {
    match kind {
        SoundKind::Voice => Capability::Voice,
        SoundKind::Effect => Capability::Effect,
        SoundKind::Music => Capability::Music,
    }
}

/// Le coût qu'un fournisseur connu annonce ; aucun pour un serveur MCP.
fn cost(account: &str, kind: Capability, prompt: &str) -> Option<String> {
    let known = Known::ALL
        .into_iter()
        .find(|known| known.account() == account)?;
    let terms = known.terms(kind);
    terms.billing.is_some().then(|| terms.cost(prompt))
}

/// Le refus d'un fournisseur, dans la langue du port : son texte ne
/// porte jamais la clé (SV-471).
fn refusal(error: ProviderError, account: &str) -> GenerateError {
    match error {
        ProviderError::Unplugged => GenerateError::Unplugged(account.to_owned()),
        ProviderError::Unconfirmed => GenerateError::Unconfirmed(account.to_owned()),
        ProviderError::NoExample => GenerateError::NoExample,
        other => GenerateError::Failed(other.to_string()),
    }
}

#[cfg(test)]
mod tests;
